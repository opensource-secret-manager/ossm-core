use assert_cmd::Command;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

struct Env {
    home: TempDir,
    proj: TempDir,
}

impl Env {
    fn new() -> Self {
        Env { home: TempDir::new().unwrap(), proj: TempDir::new().unwrap() }
    }
    fn ossm(&self) -> Command {
        let mut c = Command::cargo_bin("ossm").unwrap();
        c.env("OSSM_HOME", self.home.path())
            .current_dir(self.proj.path())
            .args(["--project", "react-hello-project"]);
        c
    }
    fn write(&self, rel: &str, s: &[u8]) {
        let p = self.proj.path().join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }
    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.proj.path().join(rel)).unwrap()
    }
    fn store(&self) -> std::path::PathBuf {
        self.home.path().join("react-hello-project").join("secrets.ossm")
    }
}

fn token_for(store: &Path, value: &str) -> String {
    let quoted = format!("\"{}\"", value.replace('"', "\"\""));
    fs::read_to_string(store)
        .unwrap()
        .lines()
        .find_map(|l| l.split_once('\t').filter(|(k, _)| *k == quoted).map(|(_, v)| v.to_string()))
        .expect("token")
}

#[test]
fn init_creates_store() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    assert!(e.store().exists());
    e.ossm().arg("init").assert().success(); // idempotent
}

#[test]
fn add_generates_masked_uuid_and_dedupes() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    e.ossm().args(["add", "921212-1234567"]).assert().success();
    e.ossm().args(["add", "921212-1234567"]).assert().success();
    let s = fs::read_to_string(e.store()).unwrap();
    let lines: Vec<_> = s.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
    assert_eq!(lines.len(), 1);
    let tok = token_for(&e.store(), "921212-1234567");
    assert!(tok.starts_with("[[MASKED-") && tok.ends_with("]]"));
}

#[test]
fn mask_and_unmask_roundtrip_and_idempotent() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    e.ossm().args(["add", "921212-1234567"]).assert().success();
    e.ossm().args(["add", "my secret key"]).assert().success();
    let orig = "const ssn = \"921212-1234567\";\nkey=my secret key\n921212-1234567";
    e.write("src/app.js", orig.as_bytes());
    e.write("README.md", b"no secrets here");

    e.ossm().args(["mask", "-f", "./"]).assert().success();
    let masked = e.read("src/app.js");
    assert!(!masked.contains("921212-1234567"));
    assert!(!masked.contains("my secret key"));
    assert_eq!(masked.matches(&token_for(&e.store(), "921212-1234567")).count(), 2);

    e.ossm().args(["mask", "-f", "./"]).assert().success();
    assert_eq!(e.read("src/app.js"), masked);

    e.ossm().args(["unmask", "-f", "./"]).assert().success();
    assert_eq!(e.read("src/app.js"), orig);
    e.ossm().args(["unmask", "-f", "./"]).assert().success();
    assert_eq!(e.read("src/app.js"), orig);
    assert_eq!(e.read("README.md"), "no secrets here");
}

#[test]
fn longest_match_wins() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    e.ossm().args(["add", "921212"]).assert().success();
    e.ossm().args(["add", "921212-1234567"]).assert().success();
    e.write("a.txt", b"x 921212-1234567 y 921212 z");
    e.ossm().arg("mask").assert().success();
    let long = token_for(&e.store(), "921212-1234567");
    let short = token_for(&e.store(), "921212");
    assert_eq!(e.read("a.txt"), format!("x {long} y {short} z"));
    e.ossm().arg("unmask").assert().success();
    assert_eq!(e.read("a.txt"), "x 921212-1234567 y 921212 z");
}

#[test]
fn skips_binary_gitignored_and_node_modules() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    e.ossm().args(["add", "921212-1234567"]).assert().success();
    e.write("bin.dat", b"\x00\x01921212-1234567");
    e.write("node_modules/x.js", b"921212-1234567");
    e.write(".gitignore", b"ignored.txt\n");
    e.write("ignored.txt", b"921212-1234567");
    fs::create_dir_all(e.proj.path().join(".git")).unwrap();
    e.ossm().arg("mask").assert().success();
    assert_eq!(fs::read(e.proj.path().join("bin.dat")).unwrap(), b"\x00\x01921212-1234567");
    assert_eq!(e.read("node_modules/x.js"), "921212-1234567");
    assert_eq!(e.read("ignored.txt"), "921212-1234567");
}

#[test]
fn dry_run_changes_nothing() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    e.ossm().args(["add", "921212-1234567"]).assert().success();
    e.write("a.txt", b"921212-1234567");
    e.ossm()
        .args(["mask", "--dry-run"])
        .assert()
        .success()
        .stdout(predicates::str::contains("a.txt"));
    assert_eq!(e.read("a.txt"), "921212-1234567");
}

#[test]
fn list_hides_values() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    e.ossm().args(["add", "921212-1234567"]).assert().success();
    e.ossm()
        .arg("list")
        .assert()
        .success()
        .stdout(predicates::str::contains("92").and(predicates::str::contains("1234567").not()));
}

#[test]
fn errors_without_init() {
    let e = Env::new();
    e.ossm().args(["add", "x"]).assert().failure();
}

use predicates::prelude::*;

#[test]
fn stdin_transform_returns_only_text_and_never_edits_files() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    e.ossm().args(["add", "#secret"]).assert().success();
    e.write("unchanged.txt", b"#secret");
    let original = "  before\n#secret\n한글 after\r\n";
    let result = e.ossm().args(["mask", "--stdin"]).write_stdin(original).assert().success().get_output().stdout.clone();
    let masked = String::from_utf8(result).unwrap();
    assert_eq!(masked, original.replace("#secret", &token_for(&e.store(), "#secret")));
    e.ossm().args(["mask", "--stdin"]).write_stdin(masked.clone()).assert().success().stdout(masked.clone());
    e.ossm().args(["unmask", "--stdin"]).write_stdin(masked).assert().success().stdout(original);
    assert_eq!(e.read("unchanged.txt"), "#secret");
    e.ossm().args(["mask", "--stdin", "-f", "unchanged.txt"]).assert().failure();
    e.ossm().args(["mask", "--stdin", "--dry-run"]).assert().failure();
}

#[test]
fn empty_store_stdin_transform_is_lossless() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    for command in ["mask", "unmask"] {
        e.ossm().args([command, "--stdin"]).write_stdin("unchanged\n").assert().success().stdout("unchanged\n");
    }
}

#[test]
fn stdin_registration_preserves_exact_value() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    e.ossm().args(["add", "--stdin"]).write_stdin("#stdin \"secret\"").assert().success();
    e.write("a.txt", b"#stdin \"secret\"");
    e.ossm().arg("mask").assert().success();
    assert!(!e.read("a.txt").contains("stdin"));
    e.ossm().arg("unmask").assert().success();
    assert_eq!(e.read("a.txt"), "#stdin \"secret\"");
    e.ossm().args(["add", "--stdin", "value"]).assert().failure();
    e.ossm().args(["add", "--stdin"]).write_stdin("line\nbreak").assert().failure();
}

#[cfg(unix)]
#[test]
fn unix_store_permissions_are_private_after_init_and_save() {
    use std::os::unix::fs::PermissionsExt;
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    assert_eq!(fs::metadata(e.store()).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(e.store().parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    fs::set_permissions(e.store(), fs::Permissions::from_mode(0o644)).unwrap();
    e.ossm().args(["add", "secret"]).assert().success();
    assert_eq!(fs::metadata(e.store()).unwrap().permissions().mode() & 0o777, 0o600);
}

#[cfg(unix)]
#[test]
fn default_unix_store_uses_user_data_directory() {
    let e = Env::new();
    let mut cmd = e.ossm();
    cmd.env_remove("OSSM_HOME").env_remove("XDG_DATA_HOME").env("HOME", e.home.path());
    cmd.arg("init").assert().success();
    #[cfg(target_os = "macos")]
    let relative = "Library/Application Support/ossm/react-hello-project/secrets.ossm";
    #[cfg(not(target_os = "macos"))]
    let relative = ".local/share/ossm/react-hello-project/secrets.ossm";
    assert!(e.home.path().join(relative).exists());
}

#[cfg(target_os = "linux")]
#[test]
fn linux_store_respects_xdg_data_home() {
    let e = Env::new();
    e.ossm().env_remove("OSSM_HOME").env("XDG_DATA_HOME", e.home.path())
        .arg("init").assert().success();
    assert!(e.home.path().join("ossm/react-hello-project/secrets.ossm").exists());
}

#[test]
fn quoted_secrets_roundtrip() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    let values = ["#demo-secret", "a\"quoted\"value", r"C:\secret\value", "한글비밀"];
    for value in values {
        e.ossm().args(["add", value]).assert().success();
        e.ossm().args(["add", value]).assert().success().stdout(predicates::str::contains("exists"));
    }
    let original = values.join(" | ");
    e.write("a.txt", original.as_bytes());
    e.ossm().arg("mask").assert().success();
    for value in values {
        assert!(!e.read("a.txt").contains(value));
        assert!(e.read("a.txt").contains(&token_for(&e.store(), value)));
    }
    e.ossm().arg("unmask").assert().success();
    assert_eq!(e.read("a.txt"), original);
}

#[test]
fn legacy_store_migrates_without_changing_literal_quotes() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    let token = "[[MASKED-5d1149c5-c5b7-4d91-b293-7a7b6d36ad87]]";
    fs::write(e.store(), format!("# legacy comment\n\"literal\"\t{token}\n")).unwrap();
    e.ossm().args(["add", "#new"]).assert().success();
    assert_eq!(token_for(&e.store(), "\"literal\""), token);
    e.write("a.txt", b"\"literal\" #new");
    e.ossm().arg("mask").assert().success();
    e.ossm().arg("unmask").assert().success();
    assert_eq!(e.read("a.txt"), "\"literal\" #new");
}

#[test]
fn missing_target_warns_and_succeeds_without_init() {
    let e = Env::new();
    for command in ["mask", "unmask"] {
        e.ossm().args([command, "-f", "missing"]).assert().success()
            .stderr(predicates::str::contains("WARNING").and(predicates::str::contains("no files processed")))
            .stdout(predicates::str::contains("done:").not());
    }
}

#[test]
fn existing_temporary_named_files_are_preserved() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    let old_store_tmp = e.store().with_extension("ossm.tmp");
    fs::write(&old_store_tmp, "keep store sibling").unwrap();
    e.ossm().args(["add", "secret"]).assert().success();
    assert_eq!(fs::read_to_string(old_store_tmp).unwrap(), "keep store sibling");
    e.write("a.txt", b"secret");
    e.write("a.txt.ossm-tmp", b"keep file sibling");
    e.ossm().args(["mask", "-f", "a.txt"]).assert().success();
    assert_eq!(e.read("a.txt.ossm-tmp"), "keep file sibling");
    e.ossm().args(["unmask", "-f", "a.txt"]).assert().success();
    assert_eq!(e.read("a.txt"), "secret");
    assert_eq!(fs::read_dir(e.proj.path()).unwrap().count(), 2);
}

#[test]
fn short_secrets_are_displayed_without_stars() {
    let e = Env::new();
    e.ossm().arg("init").assert().success();
    for value in ["a", "ab", "한글", "abc"] {
        e.ossm().args(["add", value]).assert().success();
    }
    e.ossm().arg("list").assert().success().stdout(
        predicates::str::contains("a\t[[MASKED-")
            .and(predicates::str::contains("ab\t[[MASKED-"))
            .and(predicates::str::contains("한글\t[[MASKED-"))
            .and(predicates::str::contains("ab***\t[[MASKED-"))
    );
}

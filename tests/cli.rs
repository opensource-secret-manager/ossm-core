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
    fs::read_to_string(store)
        .unwrap()
        .lines()
        .find_map(|l| l.split_once('\t').filter(|(k, _)| *k == value).map(|(_, v)| v.to_string()))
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

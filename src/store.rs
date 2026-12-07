use anyhow::{bail, Context, Result};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const HEADER: &str = "# OSSM secrets v2 — quoted values; double embedded quotes. Keep this file out of your repo.\n";

/// `<drive root>\secrets\<project>\secrets.ossm`, or `$OSSM_HOME\<project>\secrets.ossm`.
pub fn store_path(project: &str) -> Result<PathBuf> {
    if project.is_empty() || project.contains(['/', '\\']) || project == ".." || project == "." {
        bail!("invalid project name: {project:?}");
    }
    let root = match std::env::var_os("OSSM_HOME") {
        Some(h) => PathBuf::from(h),
        None => default_root()?,
    };
    Ok(root.join(project).join("secrets.ossm"))
}

#[cfg(windows)]
fn default_root() -> Result<PathBuf> {
    // Keep existing Windows stores discoverable.
    let cwd = std::env::current_dir()?;
    Ok(cwd.ancestors().last().unwrap_or(&cwd).join("secrets"))
}

#[cfg(not(windows))]
fn default_root() -> Result<PathBuf> {
    #[cfg(not(target_os = "macos"))]
    if let Some(data) = std::env::var_os("XDG_DATA_HOME").filter(|p| Path::new(p).is_absolute()) {
        return Ok(PathBuf::from(data).join("ossm"));
    }
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).context("HOME is not set; set OSSM_HOME")?;
    #[cfg(target_os = "macos")]
    let root = PathBuf::from(home).join("Library/Application Support/ossm");
    #[cfg(not(target_os = "macos"))]
    let root = PathBuf::from(home).join(".local/share/ossm");
    Ok(root)
}

pub fn init(path: &Path) -> Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    fs::create_dir_all(path.parent().unwrap())
        .with_context(|| format!("creating {}", path.parent().unwrap().display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path.parent().unwrap(), fs::Permissions::from_mode(0o700))?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(path) {
        Ok(mut file) => file.write_all(HEADER.as_bytes())?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e.into()),
    }
    Ok(true)
}

pub struct Store {
    path: PathBuf,
    pub entries: Vec<(String, String)>,
}

impl Store {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("{} not found — run `ossm init` first", path.display()))?;
        let mut entries = Vec::new();
        let quoted = text.lines().next() == Some(HEADER.trim_end());
        for (i, line) in text.lines().enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line
                .rsplit_once('\t')
                .with_context(|| format!("{}:{}: expected <original>\\t<token>", path.display(), i + 1))?;
            let key = if quoted {
                unquote(k).with_context(|| format!("{}:{}: invalid quoted value", path.display(), i + 1))?
            } else {
                k.to_string()
            };
            if key.is_empty() {
                bail!("{}:{}: empty secret", path.display(), i + 1);
            }
            entries.push((key, v.to_string()));
        }
        Ok(Store { path: path.to_path_buf(), entries })
    }

    pub fn add(&mut self, value: &str) -> Result<(String, bool)> {
        if value.is_empty() || value.contains(['\t', '\n', '\r']) {
            bail!("secret must be non-empty and contain no tabs or newlines");
        }
        if value.starts_with("[[MASKED-") {
            bail!("value looks like an OSSM token");
        }
        if let Some((_, v)) = self.entries.iter().find(|(k, _)| k == value) {
            return Ok((v.clone(), false));
        }
        let token = format!("[[MASKED-{}]]", uuid::Uuid::new_v4());
        self.entries.push((value.to_string(), token.clone()));
        Ok((token, true))
    }

    pub fn save(&self) -> Result<()> {
        let mut out = String::from(HEADER);
        for (k, v) in &self.entries {
            out.push('"');
            out.push_str(&k.replace('"', "\"\""));
            out.push('"');
            out.push('\t');
            out.push_str(v);
            out.push('\n');
        }
        crate::atomic::write_private(&self.path, out.as_bytes())?;
        Ok(())
    }
}

/// Show the first two characters, hide the rest.
pub fn hide(s: &str) -> String {
    if s.chars().count() <= 2 {
        return s.to_string();
    }
    let mut out: String = s.chars().take(2).collect();
    out.extend(std::iter::repeat_n('*', s.chars().count().saturating_sub(2).max(3)));
    out
}

fn unquote(value: &str) -> Result<String> {
    let inner = value.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
        .context("expected a quoted value")?;
    let mut chars = inner.chars();
    let mut result = String::new();
    while let Some(c) = chars.next() {
        if c == '"' && chars.next() != Some('"') {
            bail!("embedded quotes must be doubled");
        }
        result.push(c);
    }
    Ok(result)
}

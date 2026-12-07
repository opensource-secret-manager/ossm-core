use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

const HEADER: &str = "# OSSM secrets — <original>\\t<token>, one per line. Keep this file out of your repo.\n";

/// `<drive root>\secrets\<project>\secrets.ossm`, or `$OSSM_HOME\<project>\secrets.ossm`.
pub fn store_path(project: &str) -> Result<PathBuf> {
    if project.is_empty() || project.contains(['/', '\\']) || project == ".." {
        bail!("invalid project name: {project:?}");
    }
    let root = match std::env::var_os("OSSM_HOME") {
        Some(h) => PathBuf::from(h),
        None => {
            let cwd = std::env::current_dir()?;
            cwd.ancestors().last().unwrap_or(&cwd).join("secrets")
        }
    };
    Ok(root.join(project).join("secrets.ossm"))
}

pub fn init(path: &Path) -> Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    fs::create_dir_all(path.parent().unwrap())
        .with_context(|| format!("creating {}", path.parent().unwrap().display()))?;
    fs::write(path, HEADER)?;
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
        for (i, line) in text.lines().enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line
                .rsplit_once('\t')
                .with_context(|| format!("{}:{}: expected <original>\\t<token>", path.display(), i + 1))?;
            entries.push((k.to_string(), v.to_string()));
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
            out.push_str(k);
            out.push('\t');
            out.push_str(v);
            out.push('\n');
        }
        let tmp = self.path.with_extension("ossm.tmp");
        fs::write(&tmp, out)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

/// Show the first two characters, hide the rest.
pub fn hide(s: &str) -> String {
    let mut out: String = s.chars().take(2).collect();
    out.extend(std::iter::repeat_n('*', s.chars().count().saturating_sub(2).max(3)));
    out
}

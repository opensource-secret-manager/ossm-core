use anyhow::Result;
use std::fs;
use std::io::Write;
use std::path::Path;

/// Create a unique temporary file beside the destination, then replace it.
pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    write_impl(path, data, false)
}

pub fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    write_impl(path, data, true)
}

fn write_impl(path: &Path, data: &[u8], private: bool) -> Result<()> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(data)?;
    if let Ok(meta) = fs::metadata(path) {
        tmp.as_file().set_permissions(meta.permissions())?;
    }
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file().set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = private;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

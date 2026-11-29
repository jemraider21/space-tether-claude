//! Safety net for writing RON files (spec §7): validate syntax before writing,
//! snapshot the previous file, and replace atomically.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::paths;

/// Validate `text` as RON, back up any existing file at `path`, then write
/// atomically via a temporary file and rename.
pub fn write_validated(path: &Path, text: &str) -> Result<()> {
    ron::from_str::<ron::Value>(text).context("refusing to write invalid RON")?;
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    if path.exists() {
        backup(path)?;
    }
    atomic_write(path, text.as_bytes())
}

/// Copy `path` into `$XDG_STATE_HOME/space-tether/backups/<timestamp>/…`.
pub fn backup(path: &Path) -> Result<PathBuf> {
    let stamp = chrono::Local::now().format("%Y%m%dT%H%M%S%.3f").to_string();
    let rel = path
        .strip_prefix(paths::home())
        .unwrap_or(path)
        .to_string_lossy()
        .trim_start_matches('/')
        .to_string();
    let dest = paths::state_dir().join("backups").join(stamp).join(rel);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(path, &dest).with_context(|| format!("backing up {}", path.display()))?;
    Ok(dest)
}

/// Write `bytes` to `path` atomically (temp file in the same dir, then rename).
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("path has no parent")?;
    std::fs::create_dir_all(parent)?;
    let name = path.file_name().context("path has no file name")?;
    let tmp = parent.join(format!(
        ".{}.tmp-{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    std::fs::write(&tmp, bytes).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_ron() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("key");
        assert!(write_validated(&p, "(a: ").is_err());
        assert!(!p.exists());
    }

    #[test]
    fn writes_valid_ron() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("key");
        write_validated(&p, "true").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "true");
    }
}

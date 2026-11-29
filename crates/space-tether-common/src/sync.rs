//! Git-based multi-machine sync (spec §6.3). The repo holds:
//! - `skills/`: portable agent skills
//! - `config/`: non-secret RON preferences (secrets stay in the Secret Service)
//! - `usage/<hostname>.json`: one usage record per machine, so `git pull --rebase`
//!   aggregates token burn without merge conflicts.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::config::ConfigStore;
use crate::runner::CommandRunner;
use crate::usage::MachineUsage;
use crate::{paths, ron_safety};

pub struct SyncRepo<'r, R: CommandRunner> {
    pub dir: PathBuf,
    runner: &'r R,
}

impl<'r, R: CommandRunner> SyncRepo<'r, R> {
    pub fn new(dir: impl Into<PathBuf>, runner: &'r R) -> Self {
        Self {
            dir: dir.into(),
            runner,
        }
    }

    pub fn standard(runner: &'r R) -> Self {
        Self::new(paths::sync_repo(), runner)
    }

    async fn git(&self, args: &[&str]) -> Result<String> {
        let dir = self.dir.to_string_lossy();
        let mut full = vec!["-C", &dir];
        full.extend_from_slice(args);
        self.runner.output("git", &full).await
    }

    pub fn is_initialized(&self) -> bool {
        self.dir.join(".git").exists()
    }

    /// Clone `remote` or `git init` a fresh repo, then create the standard layout.
    pub async fn ensure(&self, remote: Option<&str>) -> Result<()> {
        if !self.is_initialized() {
            match remote {
                Some(url) => {
                    let dir = self.dir.to_string_lossy();
                    self.runner.output("git", &["clone", url, &dir]).await?;
                }
                None => {
                    std::fs::create_dir_all(&self.dir)?;
                    self.git(&["init", "-q"]).await?;
                }
            }
        }
        for sub in ["skills", "config", "usage"] {
            std::fs::create_dir_all(self.dir.join(sub))?;
        }
        Ok(())
    }

    pub async fn has_remote(&self) -> bool {
        self.git(&["remote"])
            .await
            .is_ok_and(|r| !r.trim().is_empty())
    }

    pub async fn pull(&self) -> Result<()> {
        if self.has_remote().await {
            self.git(&["pull", "--rebase", "--autostash", "-q"]).await?;
        }
        Ok(())
    }

    /// Copy local config keys into `config/`.
    pub fn export_config(&self, store: &ConfigStore) -> Result<usize> {
        let dest = self.dir.join("config");
        std::fs::create_dir_all(&dest)?;
        let mut n = 0;
        if let Ok(entries) = std::fs::read_dir(store.dir()) {
            for e in entries.flatten().filter(|e| e.path().is_file()) {
                std::fs::copy(e.path(), dest.join(e.file_name()))?;
                n += 1;
            }
        }
        Ok(n)
    }

    /// Copy `config/` keys into the local config, validating and backing up each file.
    pub fn import_config(&self, store: &ConfigStore) -> Result<usize> {
        let src = self.dir.join("config");
        let mut n = 0;
        for e in std::fs::read_dir(&src)?
            .flatten()
            .filter(|e| e.path().is_file())
        {
            let text = std::fs::read_to_string(e.path())?;
            ron_safety::write_validated(&store.dir().join(e.file_name()), &text)
                .with_context(|| format!("importing {}", e.path().display()))?;
            n += 1;
        }
        Ok(n)
    }

    pub fn write_usage(&self, record: &MachineUsage) -> Result<PathBuf> {
        let path = self
            .dir
            .join("usage")
            .join(format!("{}.json", record.hostname));
        ron_safety::atomic_write(&path, &serde_json::to_vec_pretty(record)?)?;
        Ok(path)
    }

    /// Commit any changes and push if a remote is configured. Returns whether a commit was made.
    pub async fn commit_and_push(&self, message: &str) -> Result<bool> {
        self.git(&["add", "-A"]).await?;
        let changed = self.git(&["diff", "--cached", "--quiet"]).await.is_err();
        if changed {
            self.git(&["commit", "-q", "-m", message]).await?;
        }
        if self.has_remote().await {
            self.git(&["push", "-q"]).await?;
        }
        Ok(changed)
    }

    pub fn skills_dir(&self) -> PathBuf {
        self.dir.join("skills")
    }
}

/// True if `dir` exists and has no entries.
pub fn is_empty_dir(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::NativeRunner;

    #[tokio::test]
    async fn init_export_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = SyncRepo::new(tmp.path().join("sync"), &NativeRunner);
        repo.ensure(None).await.unwrap();
        repo.git(&["config", "user.email", "t@example.com"])
            .await
            .unwrap();
        repo.git(&["config", "user.name", "t"]).await.unwrap();

        let store = ConfigStore::at(tmp.path().join("cfg"));
        store.save(&crate::config::Config::default()).unwrap();
        assert!(repo.export_config(&store).unwrap() > 0);
        repo.write_usage(&MachineUsage {
            hostname: "h".into(),
            ..Default::default()
        })
        .unwrap();
        assert!(repo.commit_and_push("sync").await.unwrap());
        assert!(!repo.commit_and_push("sync").await.unwrap());
    }
}

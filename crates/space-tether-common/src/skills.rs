//! Symlinks the portable `skills/` directory into each agent harness so every
//! agent sees identical OS knowledge (spec §3.5).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths;

/// Harnesses that load skills from a directory of `<name>/SKILL.md`.
pub const HARNESSES: &[(&str, &str)] = &[
    ("claude", ".claude/skills"),
    ("codex", ".codex/skills"),
    ("opencode", ".config/opencode/skills"),
];

pub fn harness_dir(harness: &str) -> Option<PathBuf> {
    HARNESSES
        .iter()
        .find(|(h, _)| *h == harness)
        .map(|(_, rel)| paths::home().join(rel))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkAction {
    Linked,
    AlreadyLinked,
    /// A real file or a link elsewhere is in the way; left untouched.
    Skipped(String),
    /// A link into the source dir whose skill no longer exists.
    RemovedStale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkResult {
    pub harness: String,
    pub skill: String,
    pub action: LinkAction,
}

/// Skill directories (containing `SKILL.md`) in `source`.
pub fn list(source: &Path) -> Result<Vec<String>> {
    let mut out: Vec<String> = std::fs::read_dir(source)
        .with_context(|| format!("reading skills dir {}", source.display()))?
        .flatten()
        .filter(|e| e.path().join("SKILL.md").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    out.sort();
    Ok(out)
}

/// Link every skill in `source` into `target`, and remove stale links into `source`.
pub fn link_into(source: &Path, target: &Path, harness: &str) -> Result<Vec<LinkResult>> {
    let source = source
        .canonicalize()
        .with_context(|| format!("resolving {}", source.display()))?;
    std::fs::create_dir_all(target)?;
    let result = |skill: &str, action| LinkResult {
        harness: harness.into(),
        skill: skill.into(),
        action,
    };
    let mut out = Vec::new();
    for skill in list(&source)? {
        let src = source.join(&skill);
        let dest = target.join(&skill);
        let action = match std::fs::read_link(&dest) {
            Ok(existing) if existing == src => LinkAction::AlreadyLinked,
            Ok(existing) => LinkAction::Skipped(format!("links to {}", existing.display())),
            Err(_) if dest.symlink_metadata().is_ok() => LinkAction::Skipped("exists".into()),
            Err(_) => {
                std::os::unix::fs::symlink(&src, &dest)
                    .with_context(|| format!("linking {}", dest.display()))?;
                LinkAction::Linked
            }
        };
        out.push(result(&skill, action));
    }
    for entry in std::fs::read_dir(target)?.flatten() {
        let p = entry.path();
        if let Ok(link) = std::fs::read_link(&p)
            && link.starts_with(&source)
            && !link.exists()
        {
            std::fs::remove_file(&p)?;
            out.push(result(
                &entry.file_name().to_string_lossy(),
                LinkAction::RemovedStale,
            ));
        }
    }
    Ok(out)
}

/// Link `source` into each named harness.
pub fn sync(source: &Path, harnesses: &[String]) -> Result<Vec<LinkResult>> {
    let mut out = Vec::new();
    for h in harnesses {
        let dir = harness_dir(h).with_context(|| format!("unknown harness {h}"))?;
        out.extend(link_into(source, &dir, h)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_cleans_up() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("skills");
        let dst = tmp.path().join("harness");
        for s in ["a", "b"] {
            std::fs::create_dir_all(src.join(s)).unwrap();
            std::fs::write(src.join(s).join("SKILL.md"), "x").unwrap();
        }
        std::fs::create_dir_all(dst.join("b")).unwrap(); // user's own skill, keep it
        let r = link_into(&src, &dst, "t").unwrap();
        assert_eq!(r[0].action, LinkAction::Linked);
        assert!(matches!(r[1].action, LinkAction::Skipped(_)));
        assert_eq!(
            link_into(&src, &dst, "t").unwrap()[0].action,
            LinkAction::AlreadyLinked
        );

        std::fs::remove_dir_all(src.join("a")).unwrap();
        let r = link_into(&src, &dst, "t").unwrap();
        assert!(r.iter().any(|x| x.action == LinkAction::RemovedStale));
        assert!(dst.join("b").is_dir());
    }
}

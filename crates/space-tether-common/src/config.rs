//! RON configuration stored in the cosmic-config layout under
//! `~/.config/cosmic/<APP_ID>/v1/`, one file per top-level key.
//!
//! The on-disk format matches what `cosmic_config::CosmicConfigEntry` reads and
//! writes, so libcosmic applets can subscribe to the same keys natively.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::agents::AgentProfile;
use crate::guardrails::GuardrailPolicy;
use crate::providers::ProviderProfile;
use crate::ron_safety;
use crate::terminal::TerminalProfile;
use crate::{APP_ID, CONFIG_VERSION, paths};

/// Top-level Space Tether configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Name of the entry in `agents` launched by default.
    pub default_agent: String,
    pub terminal: TerminalProfile,
    /// Working directory used when an agent is launched from `$HOME`.
    pub fallback_workdir: String,
    pub agents: Vec<AgentProfile>,
    pub providers: Vec<ProviderProfile>,
    pub guardrails: GuardrailPolicy,
    /// Applications whose crashes are ignored by `space-tether-crash`.
    pub muted_apps: Vec<String>,
    /// Source directory for portable skills. `None` uses the sync repo's `skills/`.
    pub skills_dir: Option<String>,
    /// Harnesses that `tether skills sync` links skills into.
    pub skill_harnesses: Vec<String>,
    /// Remote for the multi-machine sync repository, if any.
    pub sync_remote: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_agent: "claude".into(),
            terminal: TerminalProfile::default(),
            fallback_workdir: "~/Work".into(),
            agents: AgentProfile::builtin(),
            providers: ProviderProfile::builtin(),
            guardrails: GuardrailPolicy::default(),
            muted_apps: Vec::new(),
            skills_dir: None,
            skill_harnesses: vec!["claude".into(), "codex".into(), "opencode".into()],
            sync_remote: None,
        }
    }
}

impl Config {
    /// Look up an agent profile by name.
    pub fn agent(&self, name: &str) -> Option<&AgentProfile> {
        self.agents.iter().find(|a| a.name == name)
    }

    /// The default agent's profile.
    pub fn default_agent_profile(&self) -> Option<&AgentProfile> {
        self.agent(&self.default_agent)
    }

    pub fn provider(&self, name: &str) -> Option<&ProviderProfile> {
        self.providers.iter().find(|p| p.name == name)
    }
}

/// Reads and writes [`Config`] in the cosmic-config directory layout.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    dir: PathBuf,
}

macro_rules! for_each_key {
    ($m:ident) => {
        $m!(default_agent);
        $m!(terminal);
        $m!(fallback_workdir);
        $m!(agents);
        $m!(providers);
        $m!(guardrails);
        $m!(muted_apps);
        $m!(skills_dir);
        $m!(skill_harnesses);
        $m!(sync_remote);
    };
}

impl ConfigStore {
    /// The standard location: `~/.config/cosmic/<APP_ID>/v<N>/`.
    pub fn standard() -> Self {
        Self::at(
            paths::config_home()
                .join("cosmic")
                .join(APP_ID)
                .join(format!("v{CONFIG_VERSION}")),
        )
    }

    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Load the config. Missing keys fall back to defaults; a key that fails to
    /// parse is reported as an error rather than silently replaced.
    pub fn load(&self) -> Result<Config> {
        let mut cfg = Config::default();
        macro_rules! load_key {
            ($k:ident) => {
                if let Some(v) = self.read_key(stringify!($k))? {
                    cfg.$k = v;
                }
            };
        }
        for_each_key!(load_key);
        Ok(cfg)
    }

    /// Write every key of `cfg`. Each file is validated, backed up and replaced atomically.
    pub fn save(&self, cfg: &Config) -> Result<()> {
        macro_rules! save_key {
            ($k:ident) => {
                self.write_key(stringify!($k), &cfg.$k)?;
            };
        }
        for_each_key!(save_key);
        Ok(())
    }

    pub fn read_key<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let path = self.dir.join(key);
        match std::fs::read_to_string(&path) {
            Ok(text) => ron::from_str(&text)
                .map(Some)
                .with_context(|| format!("invalid RON in {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    pub fn write_key<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let text = ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default())?;
        ron_safety::write_validated(&self.dir.join(key), &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ConfigStore::at(tmp.path());
        let cfg = Config {
            default_agent: "codex".into(),
            muted_apps: vec!["firefox".into()],
            ..Default::default()
        };
        store.save(&cfg).unwrap();
        assert_eq!(store.load().unwrap(), cfg);
        assert!(tmp.path().join("default_agent").exists());
    }

    #[test]
    fn missing_dir_gives_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ConfigStore::at(tmp.path().join("nope"));
        assert_eq!(store.load().unwrap(), Config::default());
    }

    #[test]
    fn bad_key_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("muted_apps"), "[unclosed").unwrap();
        assert!(ConfigStore::at(tmp.path()).load().is_err());
    }
}

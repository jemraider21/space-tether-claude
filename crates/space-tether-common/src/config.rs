//! RON configuration stored via cosmic-config under
//! `~/.config/cosmic/<APP_ID>/v1/`.

use serde::{Deserialize, Serialize};

/// How a terminal emulator is invoked to run an agent TUI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalProfile {
    pub binary: String,
    pub exec_args: Vec<String>,
}

impl Default for TerminalProfile {
    fn default() -> Self {
        Self {
            binary: "cosmic-term".into(),
            exec_args: vec!["-e".into()],
        }
    }
}

/// Default auto-approve behaviour for agent sessions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalMode {
    #[default]
    AskEveryTime,
    AllowlistedWorkspacesOnly,
    AutoApproveAll,
}

/// Structured guardrails (spec §6.2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardrailPolicy {
    pub default_mode: ApprovalMode,
    /// Per-agent overrides, keyed by agent name.
    pub overrides: Vec<(String, ApprovalMode)>,
    /// Mode used for system-triggered sessions such as crash diagnosis.
    pub automated_mode: ApprovalMode,
}

/// Top-level Space Tether configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub default_agent: String,
    pub terminal: TerminalProfile,
    /// Working directory used when an agent is launched from `$HOME`.
    pub fallback_workdir: String,
    pub guardrails: GuardrailPolicy,
    pub muted_apps: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_agent: "claude".into(),
            terminal: TerminalProfile::default(),
            fallback_workdir: "~/Work".into(),
            guardrails: GuardrailPolicy::default(),
            muted_apps: Vec::new(),
        }
    }
}

impl Config {
    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }

    pub fn from_ron(s: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ron_round_trip() {
        let cfg = Config::default();
        let text = cfg.to_ron().unwrap();
        assert_eq!(Config::from_ron(&text).unwrap(), cfg);
    }
}

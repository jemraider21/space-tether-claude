//! Structured auto-approve guardrails (spec §6.2).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalMode {
    /// The agent asks before every tool use (its own default behaviour).
    #[default]
    AskEveryTime,
    /// Auto-approve only inside `GuardrailPolicy::allowlisted_workspaces`.
    AllowlistedWorkspacesOnly,
    /// Auto-approve everywhere.
    AutoApproveAll,
    /// Read-only / plan mode: the agent may inspect but not change anything.
    ReadOnly,
}

/// What started a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The user launched it (panel, CLI, hub).
    Interactive,
    /// A system workflow launched it (e.g. crash diagnosis).
    Automated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardrailPolicy {
    pub default_mode: ApprovalMode,
    /// Per-agent overrides, keyed by agent name.
    pub overrides: Vec<(String, ApprovalMode)>,
    /// Mode for system-triggered sessions. Applied regardless of interactive settings.
    pub automated_mode: ApprovalMode,
    pub allowlisted_workspaces: Vec<String>,
}

impl Default for GuardrailPolicy {
    fn default() -> Self {
        Self {
            default_mode: ApprovalMode::AskEveryTime,
            overrides: Vec::new(),
            automated_mode: ApprovalMode::ReadOnly,
            allowlisted_workspaces: Vec::new(),
        }
    }
}

/// The concrete behaviour for one launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effective {
    Ask,
    AutoApprove,
    ReadOnly,
}

impl GuardrailPolicy {
    pub fn mode_for(&self, agent: &str, trigger: Trigger) -> ApprovalMode {
        if trigger == Trigger::Automated {
            return self.automated_mode;
        }
        self.overrides
            .iter()
            .find(|(name, _)| name == agent)
            .map(|(_, m)| *m)
            .unwrap_or(self.default_mode)
    }

    pub fn resolve(&self, agent: &str, trigger: Trigger, workdir: &Path) -> Effective {
        match self.mode_for(agent, trigger) {
            ApprovalMode::AskEveryTime => Effective::Ask,
            ApprovalMode::ReadOnly => Effective::ReadOnly,
            ApprovalMode::AutoApproveAll => Effective::AutoApprove,
            ApprovalMode::AllowlistedWorkspacesOnly => {
                let allowed = self
                    .allowlisted_workspaces
                    .iter()
                    .any(|w| workdir.starts_with(paths::expand_tilde(w)));
                if allowed {
                    Effective::AutoApprove
                } else {
                    Effective::Ask
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automated_ignores_interactive_auto_approve() {
        let p = GuardrailPolicy {
            default_mode: ApprovalMode::AutoApproveAll,
            ..Default::default()
        };
        assert_eq!(
            p.resolve("claude", Trigger::Automated, Path::new("/")),
            Effective::ReadOnly
        );
        assert_eq!(
            p.resolve("claude", Trigger::Interactive, Path::new("/")),
            Effective::AutoApprove
        );
    }

    #[test]
    fn overrides_and_allowlist() {
        let p = GuardrailPolicy {
            default_mode: ApprovalMode::AutoApproveAll,
            overrides: vec![("claude".into(), ApprovalMode::AllowlistedWorkspacesOnly)],
            allowlisted_workspaces: vec!["/sandbox".into()],
            ..Default::default()
        };
        let i = Trigger::Interactive;
        assert_eq!(
            p.resolve("claude", i, Path::new("/sandbox/x")),
            Effective::AutoApprove
        );
        assert_eq!(p.resolve("claude", i, Path::new("/home")), Effective::Ask);
        assert_eq!(
            p.resolve("ollama", i, Path::new("/home")),
            Effective::AutoApprove
        );
    }
}

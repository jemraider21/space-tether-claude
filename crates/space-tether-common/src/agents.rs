//! Agent profiles: how to run each coding-agent CLI interactively and headless.

use serde::{Deserialize, Serialize};

use crate::guardrails::Effective;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentProfile {
    /// Short identifier, e.g. `claude`.
    pub name: String,
    pub display_name: String,
    /// Base argv, e.g. `["claude"]`.
    pub command: Vec<String>,
    /// Args that switch to non-interactive mode, placed before the prompt text.
    pub prompt_args: Vec<String>,
    /// Args placed before an initial prompt in an interactive session (empty = positional).
    pub initial_prompt_args: Vec<String>,
    /// Flag that selects a model, e.g. `--model`.
    pub model_arg: Option<String>,
    pub model: Option<String>,
    /// Provider from `Config::providers` this agent is wired to, if any.
    pub provider: Option<String>,
    /// Args added when guardrails resolve to auto-approve.
    pub auto_approve_args: Vec<String>,
    /// Args added when guardrails resolve to read-only. Empty = agent has no
    /// read-only mode, so it falls back to asking every time.
    pub read_only_args: Vec<String>,
}

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

impl AgentProfile {
    /// Profiles for the agent CLIs Space Tether supports out of the box.
    pub fn builtin() -> Vec<Self> {
        vec![
            Self {
                name: "claude".into(),
                display_name: "Claude Code".into(),
                command: v(&["claude"]),
                prompt_args: v(&["-p"]),
                model_arg: Some("--model".into()),
                auto_approve_args: v(&["--permission-mode", "bypassPermissions"]),
                read_only_args: v(&["--permission-mode", "plan"]),
                ..Default::default()
            },
            Self {
                name: "codex".into(),
                display_name: "Codex".into(),
                command: v(&["codex"]),
                prompt_args: v(&["exec"]),
                model_arg: Some("-m".into()),
                auto_approve_args: v(&["--full-auto"]),
                read_only_args: v(&["--sandbox", "read-only"]),
                ..Default::default()
            },
            Self {
                name: "gemini".into(),
                display_name: "Gemini CLI".into(),
                command: v(&["gemini"]),
                prompt_args: v(&["-p"]),
                initial_prompt_args: v(&["-i"]),
                model_arg: Some("-m".into()),
                auto_approve_args: v(&["--approval-mode", "yolo"]),
                ..Default::default()
            },
            Self {
                name: "opencode".into(),
                display_name: "OpenCode".into(),
                command: v(&["opencode"]),
                prompt_args: v(&["run"]),
                initial_prompt_args: v(&["--prompt"]),
                model_arg: Some("--model".into()),
                ..Default::default()
            },
        ]
    }

    fn guard_and_model_args(&self, guard: Effective) -> Vec<String> {
        let mut args = match guard {
            Effective::Ask => Vec::new(),
            Effective::AutoApprove => self.auto_approve_args.clone(),
            Effective::ReadOnly => self.read_only_args.clone(),
        };
        if let (Some(flag), Some(model)) = (&self.model_arg, &self.model) {
            args.push(flag.clone());
            args.push(model.clone());
        }
        args
    }

    /// Argv for an interactive session, optionally seeded with a first prompt.
    pub fn interactive_argv(&self, guard: Effective, initial_prompt: Option<&str>) -> Vec<String> {
        let mut argv = self.command.clone();
        argv.extend(self.guard_and_model_args(guard));
        if let Some(p) = initial_prompt {
            argv.extend(self.initial_prompt_args.iter().cloned());
            argv.push(p.to_string());
        }
        argv
    }

    /// Argv for a non-interactive, streaming prompt.
    pub fn prompt_argv(&self, guard: Effective, text: &str) -> Vec<String> {
        let mut argv = self.command.clone();
        argv.extend(self.prompt_args.iter().cloned());
        argv.extend(self.guard_and_model_args(guard));
        argv.push(text.to_string());
        argv
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude() -> AgentProfile {
        AgentProfile::builtin().remove(0)
    }

    #[test]
    fn interactive_read_only_with_prompt() {
        let argv = claude().interactive_argv(Effective::ReadOnly, Some("diagnose 42"));
        assert_eq!(argv, ["claude", "--permission-mode", "plan", "diagnose 42"]);
    }

    #[test]
    fn prompt_with_model() {
        let mut c = AgentProfile::builtin().remove(1);
        c.model = Some("gpt-5".into());
        assert_eq!(
            c.prompt_argv(Effective::Ask, "hi"),
            ["codex", "exec", "-m", "gpt-5", "hi"]
        );
    }

    #[test]
    fn missing_read_only_falls_back_to_ask() {
        let g = AgentProfile::builtin().remove(2);
        assert_eq!(g.interactive_argv(Effective::ReadOnly, None), ["gemini"]);
    }
}

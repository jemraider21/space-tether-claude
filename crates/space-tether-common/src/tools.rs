//! Declarative Tool Registry (spec §4): detects agent CLIs and desktop apps via
//! `$PATH`, mise shims, Flatpak exports and `.desktop` entries, checks CLI sign-in
//! state, and knows how to install what is missing.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Install {
    /// `mise use -g <package>`
    Mise(String),
    /// `flatpak install flathub <app id>`
    Flatpak(String),
    /// Open a download page.
    Web(String),
}

impl Install {
    /// Argv that performs the install, or `None` for a web page.
    pub fn argv(&self) -> Option<Vec<String>> {
        match self {
            Install::Mise(pkg) => Some(vec!["mise".into(), "use".into(), "-g".into(), pkg.clone()]),
            Install::Flatpak(id) => Some(vec![
                "flatpak".into(),
                "install".into(),
                "-y".into(),
                "flathub".into(),
                id.clone(),
            ]),
            Install::Web(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolKind {
    AgentCli,
    LocalInference,
    Utility,
}

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub kind: ToolKind,
    /// Executable name looked up on `$PATH` / mise shims.
    pub binary: Option<&'static str>,
    /// `.desktop` / Flatpak app IDs that also count as installed.
    pub desktop_ids: &'static [&'static str],
    /// Credential files (relative to `$HOME`) whose presence means "signed in".
    pub auth_files: &'static [&'static str],
    /// Environment variables that also provide credentials.
    pub auth_env: &'static [&'static str],
    pub install: fn() -> Install,
}

pub const REGISTRY: &[ToolSpec] = &[
    ToolSpec {
        id: "claude",
        display_name: "Claude Code",
        kind: ToolKind::AgentCli,
        binary: Some("claude"),
        desktop_ids: &[],
        auth_files: &[".claude/.credentials.json"],
        auth_env: &["ANTHROPIC_API_KEY"],
        install: || Install::Mise("npm:@anthropic-ai/claude-code".into()),
    },
    ToolSpec {
        id: "codex",
        display_name: "Codex",
        kind: ToolKind::AgentCli,
        binary: Some("codex"),
        desktop_ids: &[],
        auth_files: &[".codex/auth.json"],
        auth_env: &["OPENAI_API_KEY"],
        install: || Install::Mise("npm:@openai/codex".into()),
    },
    ToolSpec {
        id: "gemini",
        display_name: "Gemini CLI",
        kind: ToolKind::AgentCli,
        binary: Some("gemini"),
        desktop_ids: &[],
        auth_files: &[".gemini/oauth_creds.json"],
        auth_env: &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        install: || Install::Mise("npm:@google/gemini-cli".into()),
    },
    ToolSpec {
        id: "opencode",
        display_name: "OpenCode",
        kind: ToolKind::AgentCli,
        binary: Some("opencode"),
        desktop_ids: &[],
        auth_files: &[".local/share/opencode/auth.json"],
        auth_env: &[],
        install: || Install::Mise("npm:opencode-ai".into()),
    },
    ToolSpec {
        id: "ollama",
        display_name: "Ollama",
        kind: ToolKind::LocalInference,
        binary: Some("ollama"),
        desktop_ids: &[],
        auth_files: &[],
        auth_env: &[],
        install: || Install::Web("https://ollama.com/download/linux".into()),
    },
    ToolSpec {
        id: "lmstudio",
        display_name: "LM Studio",
        kind: ToolKind::LocalInference,
        binary: Some("lms"),
        desktop_ids: &["lm-studio", "LM-Studio", "ai.lmstudio.LMStudio"],
        auth_files: &[],
        auth_env: &[],
        install: || Install::Web("https://lmstudio.ai/download".into()),
    },
    ToolSpec {
        id: "mise",
        display_name: "mise",
        kind: ToolKind::Utility,
        binary: Some("mise"),
        desktop_ids: &[],
        auth_files: &[],
        auth_env: &[],
        install: || Install::Web("https://mise.jdx.dev/getting-started.html".into()),
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Location {
    Path(PathBuf),
    MiseShim(PathBuf),
    Desktop(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthState {
    /// The tool has no sign-in concept.
    NotApplicable,
    SignedIn,
    SignedOut,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolStatus {
    pub id: String,
    pub display_name: String,
    pub kind: ToolKind,
    pub location: Option<Location>,
    pub auth: AuthState,
    /// Present only while the tool is missing, so the UI can hide the button once detected.
    pub install: Option<Install>,
}

impl ToolStatus {
    pub fn installed(&self) -> bool {
        self.location.is_some()
    }
}

fn mise_shims() -> PathBuf {
    std::env::var_os("MISE_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::home().join(".local/share/mise"))
        .join("shims")
}

fn desktop_dirs() -> Vec<PathBuf> {
    let home = paths::home();
    vec![
        home.join(".local/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ]
}

fn locate(spec: &ToolSpec) -> Option<Location> {
    if let Some(bin) = spec.binary {
        if let Some(p) = paths::which(bin) {
            return Some(Location::Path(p));
        }
        let shim = mise_shims().join(bin);
        if paths::is_executable(&shim) {
            return Some(Location::MiseShim(shim));
        }
    }
    desktop_dirs().into_iter().find_map(|dir| {
        spec.desktop_ids
            .iter()
            .map(|id| dir.join(format!("{id}.desktop")))
            .find(|p| p.exists())
            .map(Location::Desktop)
    })
}

fn auth(spec: &ToolSpec) -> AuthState {
    if spec.auth_files.is_empty() && spec.auth_env.is_empty() {
        return AuthState::NotApplicable;
    }
    let home = paths::home();
    let file = spec.auth_files.iter().any(|f| home.join(f).exists());
    let env = spec
        .auth_env
        .iter()
        .any(|v| std::env::var_os(v).is_some_and(|s| !s.is_empty()));
    if file || env {
        AuthState::SignedIn
    } else {
        AuthState::SignedOut
    }
}

pub fn status(spec: &ToolSpec) -> ToolStatus {
    let location = locate(spec);
    ToolStatus {
        id: spec.id.into(),
        display_name: spec.display_name.into(),
        kind: spec.kind,
        install: location.is_none().then(|| (spec.install)()),
        auth: auth(spec),
        location,
    }
}

/// Status of every tool in the registry.
pub fn scan() -> Vec<ToolStatus> {
    REGISTRY.iter().map(status).collect()
}

pub fn find(id: &str) -> Option<&'static ToolSpec> {
    REGISTRY.iter().find(|s| s.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_ids_unique() {
        let mut ids: Vec<_> = REGISTRY.iter().map(|s| s.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), REGISTRY.len());
    }

    #[test]
    fn mise_install_argv() {
        let argv = Install::Mise("npm:x".into()).argv().unwrap();
        assert_eq!(argv, ["mise", "use", "-g", "npm:x"]);
    }
}

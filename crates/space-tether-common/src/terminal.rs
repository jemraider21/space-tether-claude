//! Terminal emulator profiles and auto-detection (spec §6.1).

use serde::{Deserialize, Serialize};

use crate::paths;

/// How a terminal emulator is invoked to run a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalProfile {
    pub binary: String,
    /// Arguments placed between the binary and the command, e.g. `["-e"]` or `["--"]`.
    pub exec_args: Vec<String>,
    /// Argument that sets the working directory, if the terminal has one.
    #[serde(default)]
    pub workdir_arg: Option<String>,
}

impl Default for TerminalProfile {
    fn default() -> Self {
        known("cosmic-term").expect("cosmic-term is a known terminal")
    }
}

/// Terminals Space Tether knows how to drive: (binary, exec args, workdir arg).
const KNOWN: &[(&str, &[&str], Option<&str>)] = &[
    ("cosmic-term", &["-e"], None),
    ("ghostty", &["-e"], None),
    ("alacritty", &["-e"], Some("--working-directory")),
    ("kitty", &[], Some("--directory")),
    ("wezterm", &["start", "--"], None),
    ("foot", &[], Some("--working-directory")),
];

/// The profile for a known terminal binary.
pub fn known(binary: &str) -> Option<TerminalProfile> {
    KNOWN
        .iter()
        .find(|(b, _, _)| *b == binary)
        .map(|(b, args, wd)| TerminalProfile {
            binary: (*b).into(),
            exec_args: args.iter().map(|s| (*s).into()).collect(),
            workdir_arg: wd.map(Into::into),
        })
}

/// Known terminals installed on this machine, in preference order.
pub fn detect() -> Vec<TerminalProfile> {
    KNOWN
        .iter()
        .filter(|(b, _, _)| paths::which(b).is_some())
        .filter_map(|(b, _, _)| known(b))
        .collect()
}

impl TerminalProfile {
    /// Full argv to run `command` inside this terminal.
    pub fn wrap(&self, command: &[String], workdir: Option<&std::path::Path>) -> Vec<String> {
        let mut argv = vec![self.binary.clone()];
        if let (Some(flag), Some(dir)) = (&self.workdir_arg, workdir) {
            argv.push(flag.clone());
            argv.push(dir.display().to_string());
        }
        argv.extend(self.exec_args.iter().cloned());
        argv.extend(command.iter().cloned());
        argv
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_cosmic_term() {
        let t = TerminalProfile::default();
        assert_eq!(
            t.wrap(&["claude".into()], None),
            ["cosmic-term", "-e", "claude"]
        );
    }

    #[test]
    fn wrap_with_workdir() {
        let t = known("foot").unwrap();
        let argv = t.wrap(&["codex".into()], Some(std::path::Path::new("/w")));
        assert_eq!(argv, ["foot", "--working-directory", "/w", "codex"]);
    }
}

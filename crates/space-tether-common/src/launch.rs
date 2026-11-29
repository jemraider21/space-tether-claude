//! Building and spawning agent sessions, shared by the CLI, applets and crash daemon.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result};

use crate::config::Config;
use crate::guardrails::Trigger;
use crate::paths;
use crate::runner::DynRunner;

/// A fully resolved launch: the argv to run and the directory to run it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub argv: Vec<String>,
    pub workdir: PathBuf,
}

/// The launch directory: `explicit`, else the current dir, or `fallback_workdir`
/// when the current dir is `$HOME`.
pub fn workdir(cfg: &Config, explicit: Option<&Path>) -> PathBuf {
    if let Some(d) = explicit {
        return d.to_path_buf();
    }
    let home = paths::home();
    let cwd = std::env::current_dir().unwrap_or_else(|_| home.clone());
    if cwd == home {
        let fallback = paths::expand_tilde(&cfg.fallback_workdir);
        if fallback.is_dir() {
            return fallback;
        }
    }
    cwd
}

/// Plan an interactive session for `agent` (or the default agent) in the configured terminal.
pub fn plan(
    cfg: &Config,
    agent: Option<&str>,
    workdir: &Path,
    prompt: Option<&str>,
    trigger: Trigger,
) -> Result<LaunchPlan> {
    let name = agent.unwrap_or(&cfg.default_agent);
    let profile = cfg.agent(name).with_context(|| {
        let known: Vec<_> = cfg.agents.iter().map(|a| a.name.as_str()).collect();
        format!("unknown agent {name:?} (known: {})", known.join(", "))
    })?;
    let guard = cfg.guardrails.resolve(&profile.name, trigger, workdir);
    let inner = profile.interactive_argv(guard, prompt);
    Ok(LaunchPlan {
        argv: cfg.terminal.wrap(&inner, Some(workdir)),
        workdir: workdir.to_path_buf(),
    })
}

/// Spawn `plan` detached from the caller (own process group, no stdio).
pub fn spawn(runner: &dyn DynRunner, plan: &LaunchPlan) -> Result<()> {
    let (program, args) = plan.argv.split_first().context("empty command")?;
    runner
        .command(program.as_ref())
        .args(args)
        .current_dir(&plan.workdir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .with_context(|| format!("starting {program}"))?;
    Ok(())
}

/// Quote an argv for display as a shell command.
pub fn shell_quote(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            let safe = !a.is_empty()
                && a.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./=:%+@".contains(c));
            if safe {
                a.clone()
            } else {
                format!("'{}'", a.replace('\'', r"'\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_default_agent() {
        let cfg = Config::default();
        let p = plan(&cfg, None, Path::new("/w"), None, Trigger::Interactive).unwrap();
        assert_eq!(p.argv, ["cosmic-term", "-e", "claude"]);
        assert!(
            plan(
                &cfg,
                Some("nope"),
                Path::new("/w"),
                None,
                Trigger::Interactive
            )
            .is_err()
        );
    }

    #[test]
    fn quoting() {
        assert_eq!(
            shell_quote(&["a".into(), "b c".into(), "it's".into()]),
            r"a 'b c' 'it'\''s'"
        );
    }
}

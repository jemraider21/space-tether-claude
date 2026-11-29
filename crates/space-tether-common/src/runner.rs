//! All external command execution goes through [`CommandRunner`] so the
//! native build can later be swapped for `flatpak-spawn --host` (spec §7).

use std::ffi::OsStr;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::process::Command;

pub trait CommandRunner: Send + Sync {
    /// Build a command for `program` on the host.
    fn command(&self, program: &OsStr) -> Command;

    /// Run to completion and return stdout, failing on a non-zero exit.
    fn output<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
    ) -> impl Future<Output = Result<String>> + Send + 'a
    where
        Self: Sized,
    {
        async move {
            let out = self
                .command(program.as_ref())
                .args(args)
                .stdin(Stdio::null())
                .output()
                .await
                .with_context(|| format!("running {program}"))?;
            if !out.status.success() {
                bail!(
                    "{program} {} failed ({}): {}",
                    args.join(" "),
                    out.status,
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        }
    }
}

/// Runs commands directly with `tokio::process::Command`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeRunner;

impl CommandRunner for NativeRunner {
    fn command(&self, program: &OsStr) -> Command {
        Command::new(program)
    }
}

/// Runs commands on the host from inside a Flatpak sandbox.
#[derive(Debug, Default, Clone, Copy)]
pub struct FlatpakRunner;

impl CommandRunner for FlatpakRunner {
    fn command(&self, program: &OsStr) -> Command {
        let mut cmd = Command::new("flatpak-spawn");
        cmd.arg("--host").arg(program);
        cmd
    }
}

/// Native runner normally; Flatpak runner when running inside a sandbox.
pub fn detect() -> Box<dyn DynRunner> {
    if std::path::Path::new("/.flatpak-info").exists() {
        Box::new(FlatpakRunner)
    } else {
        Box::new(NativeRunner)
    }
}

/// Object-safe subset of [`CommandRunner`].
pub trait DynRunner: Send + Sync {
    fn command(&self, program: &OsStr) -> Command;
}

impl<T: CommandRunner> DynRunner for T {
    fn command(&self, program: &OsStr) -> Command {
        CommandRunner::command(self, program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn native_output() {
        assert_eq!(NativeRunner.output("echo", &["hi"]).await.unwrap(), "hi\n");
    }

    #[tokio::test]
    async fn native_failure() {
        assert!(NativeRunner.output("false", &[]).await.is_err());
    }
}

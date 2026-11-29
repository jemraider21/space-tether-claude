//! `tether`: the Space Tether command-line interface.

mod commands;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "tether",
    version,
    about = "Agentic workflows for COSMIC Desktop"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Launch an agent in the configured terminal.
    Launch(commands::LaunchArgs),
    /// Run a non-interactive prompt and stream the response.
    Prompt(commands::PromptArgs),
    /// Show or set the default agent.
    Default { name: Option<String> },
    /// Poll providers and atomically write the usage snapshot.
    UsageSync {
        /// Don't write this machine's record to the sync repo.
        #[arg(long)]
        no_git: bool,
    },
    /// Manage portable agent skills.
    Skills {
        #[command(subcommand)]
        command: commands::SkillsCommand,
    },
    /// Send a session status update to space-tether-watch.
    WatchReport(commands::WatchArgs),
    /// Sync config, skills and usage across machines via Git.
    Sync(commands::SyncArgs),
    /// List agent CLIs, local inference servers and terminals.
    Tools,
    /// Discover models from configured providers.
    Models {
        /// Query providers instead of showing the cache.
        #[arg(long)]
        refresh: bool,
    },
    /// Manage provider API keys in the Secret Service.
    Secret {
        #[command(subcommand)]
        command: commands::SecretCommand,
    },
    /// Inspect the configuration.
    Config {
        #[command(subcommand)]
        command: commands::ConfigCommand,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Launch(a) => commands::launch(a).await,
        Command::Prompt(a) => commands::prompt(a).await,
        Command::Default { name } => commands::default(name),
        Command::UsageSync { no_git } => commands::usage_sync(no_git).await,
        Command::Skills { command } => commands::skills(command),
        Command::WatchReport(a) => commands::watch_report(a).await,
        Command::Sync(a) => commands::sync(a).await,
        Command::Tools => commands::tools(),
        Command::Models { refresh } => commands::models(refresh).await,
        Command::Secret { command } => commands::secret(command).await,
        Command::Config { command } => commands::config(command),
    }
}

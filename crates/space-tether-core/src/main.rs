//! `tether`: the Space Tether command-line interface.

use anyhow::Result;
use clap::{Parser, Subcommand};
use space_tether_common::config::Config;

#[derive(Parser)]
#[command(name = "tether", version, about = "Agentic workflows for COSMIC Desktop")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Launch the default agent in the configured terminal.
    Launch,
    /// Run a non-interactive prompt and stream the response.
    Prompt { text: String },
    /// Show or set the default agent.
    Default { name: Option<String> },
    /// Poll providers and write the usage snapshot.
    UsageSync,
    /// Manage portable agent skills.
    Skills {
        #[command(subcommand)]
        command: SkillsCommand,
    },
    /// Send a session status report to space-tether-watch.
    WatchReport,
}

#[derive(Subcommand)]
enum SkillsCommand {
    /// Symlink skills/ into each agent harness.
    Sync,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = Config::default();

    match cli.command {
        Command::Default { name: None } => println!("{}", config.default_agent),
        Command::Launch
        | Command::Prompt { .. }
        | Command::Default { .. }
        | Command::UsageSync
        | Command::Skills { .. }
        | Command::WatchReport => anyhow::bail!("not implemented yet"),
    }
    Ok(())
}

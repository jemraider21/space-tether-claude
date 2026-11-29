use std::io::{IsTerminal, Read};
use std::path::PathBuf;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use space_tether_common::config::{Config, ConfigStore};
use space_tether_common::guardrails::Trigger;
use space_tether_common::ipc::{self, SessionState, SessionStatus};
use space_tether_common::providers::{self, ModelCache};
use space_tether_common::runner::{CommandRunner, NativeRunner};
use space_tether_common::sync::SyncRepo;
use space_tether_common::tools::{AuthState, Install, Location};
use space_tether_common::{paths, secrets, skills, terminal, tools, usage};

fn load() -> Result<(ConfigStore, Config)> {
    let store = ConfigStore::standard();
    let cfg = store.load()?;
    Ok((store, cfg))
}

fn agent<'a>(
    cfg: &'a Config,
    name: Option<&str>,
) -> Result<&'a space_tether_common::agents::AgentProfile> {
    let name = name.unwrap_or(&cfg.default_agent);
    cfg.agent(name).with_context(|| {
        let known: Vec<_> = cfg.agents.iter().map(|a| a.name.as_str()).collect();
        format!("unknown agent {name:?} (known: {})", known.join(", "))
    })
}

/// The launch directory: the current dir, or `fallback_workdir` when invoked from `$HOME`.
fn workdir(cfg: &Config, explicit: Option<PathBuf>) -> PathBuf {
    if let Some(d) = explicit {
        return d;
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

fn shell_quote(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if !a.is_empty()
                && a.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./=:%+@".contains(c))
            {
                a.clone()
            } else {
                format!("'{}'", a.replace('\'', r"'\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Args)]
pub struct LaunchArgs {
    /// Agent to launch (defaults to `default_agent`).
    #[arg(long, short)]
    agent: Option<String>,
    /// Working directory (defaults to the current dir, or `fallback_workdir` from `$HOME`).
    #[arg(long, short = 'C')]
    workdir: Option<PathBuf>,
    /// Initial prompt for the session.
    #[arg(long, short)]
    prompt: Option<String>,
    /// Mark this as a system-triggered session (applies `automated_mode` guardrails).
    #[arg(long)]
    automated: bool,
    /// Print the command instead of running it.
    #[arg(long)]
    dry_run: bool,
}

pub async fn launch(a: LaunchArgs) -> Result<()> {
    let (_, cfg) = load()?;
    let profile = agent(&cfg, a.agent.as_deref())?;
    let dir = workdir(&cfg, a.workdir);
    let trigger = if a.automated {
        Trigger::Automated
    } else {
        Trigger::Interactive
    };
    let guard = cfg.guardrails.resolve(&profile.name, trigger, &dir);
    let inner = profile.interactive_argv(guard, a.prompt.as_deref());
    let argv = cfg.terminal.wrap(&inner, Some(&dir));
    if a.dry_run {
        println!(
            "cd {} && {}",
            shell_quote(&[dir.display().to_string()]),
            shell_quote(&argv)
        );
        return Ok(());
    }
    let mut cmd = NativeRunner.command(argv[0].as_ref());
    cmd.args(&argv[1..])
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    cmd.spawn()
        .with_context(|| format!("starting terminal {:?}", cfg.terminal.binary))?;
    Ok(())
}

#[derive(Args)]
pub struct PromptArgs {
    /// Prompt text. Reads stdin when omitted.
    text: Option<String>,
    #[arg(long, short)]
    agent: Option<String>,
    #[arg(long, short = 'C')]
    workdir: Option<PathBuf>,
    #[arg(long)]
    dry_run: bool,
}

pub async fn prompt(a: PromptArgs) -> Result<()> {
    let (_, cfg) = load()?;
    let profile = agent(&cfg, a.agent.as_deref())?;
    let text = match a.text {
        Some(t) => t,
        None => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            s
        }
    };
    let dir = workdir(&cfg, a.workdir);
    let guard = cfg
        .guardrails
        .resolve(&profile.name, Trigger::Interactive, &dir);
    let argv = profile.prompt_argv(guard, &text);
    if a.dry_run {
        println!("{}", shell_quote(&argv));
        return Ok(());
    }
    let status = NativeRunner
        .command(argv[0].as_ref())
        .args(&argv[1..])
        .current_dir(&dir)
        .stdin(Stdio::null())
        .status()
        .await
        .with_context(|| format!("running {}", argv[0]))?;
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

pub fn default(name: Option<String>) -> Result<()> {
    let (store, mut cfg) = load()?;
    match name {
        None => println!("{}", cfg.default_agent),
        Some(n) => {
            agent(&cfg, Some(&n))?;
            cfg.default_agent = n;
            store.write_key("default_agent", &cfg.default_agent)?;
            println!("default agent: {}", cfg.default_agent);
        }
    }
    Ok(())
}

pub async fn usage_sync(no_git: bool) -> Result<()> {
    let repo = SyncRepo::standard(&NativeRunner);
    let use_git = !no_git && repo.is_initialized();
    if use_git && let Err(e) = repo.pull().await {
        eprintln!("warning: sync pull failed: {e:#}");
    }
    let snap = usage::collect(chrono::Utc::now());
    snap.save()?;
    for p in &snap.providers {
        match &p.error {
            Some(e) => eprintln!("{}: error: {e}", p.provider),
            None => println!(
                "{}: {} tokens today, {} in last 5h{}{}",
                p.provider,
                p.tokens_today,
                p.tokens_last_5h,
                p.session_fraction
                    .map(|f| format!(", 5h limit {:.0}%", f * 100.0))
                    .unwrap_or_default(),
                p.weekly_fraction
                    .map(|f| format!(", weekly {:.0}%", f * 100.0))
                    .unwrap_or_default(),
            ),
        }
    }
    if use_git {
        repo.write_usage(&snap.local_record())?;
        let msg = format!("usage: {}", snap.hostname);
        if let Err(e) = repo.commit_and_push(&msg).await {
            eprintln!("warning: sync push failed: {e:#}");
        }
    }
    println!("wrote {}", paths::usage_file().display());
    Ok(())
}

#[derive(Subcommand)]
pub enum SkillsCommand {
    /// Symlink skills into each enabled agent harness.
    Sync {
        /// Skills directory (defaults to `skills_dir`, then the sync repo's `skills/`).
        #[arg(long)]
        source: Option<PathBuf>,
    },
    /// List available skills.
    List {
        #[arg(long)]
        source: Option<PathBuf>,
    },
}

fn skills_source(cfg: &Config, explicit: Option<PathBuf>) -> PathBuf {
    explicit
        .or_else(|| cfg.skills_dir.as_deref().map(paths::expand_tilde))
        .unwrap_or_else(|| paths::sync_repo().join("skills"))
}

pub fn skills(cmd: SkillsCommand) -> Result<()> {
    let (_, cfg) = load()?;
    match cmd {
        SkillsCommand::List { source } => {
            for s in skills::list(&skills_source(&cfg, source))? {
                println!("{s}");
            }
        }
        SkillsCommand::Sync { source } => {
            let src = skills_source(&cfg, source);
            for r in skills::sync(&src, &cfg.skill_harnesses)? {
                println!("{:<9} {:<24} {:?}", r.harness, r.skill, r.action);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, ValueEnum)]
pub enum HookSource {
    Claude,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum StateArg {
    Running,
    Blocked,
    Idle,
    Exited,
}

#[derive(Args)]
pub struct WatchArgs {
    /// Read a hook payload from stdin (e.g. a Claude Code hook).
    #[arg(long, conflicts_with_all = ["session", "state"])]
    from_hook: Option<HookSource>,
    #[arg(long, required_unless_present = "from_hook")]
    session: Option<String>,
    #[arg(long, default_value = "claude")]
    agent: String,
    #[arg(long, required_unless_present = "from_hook")]
    state: Option<StateArg>,
    #[arg(long)]
    message: Option<String>,
    /// Don't fail when the watch applet isn't running.
    #[arg(long)]
    quiet: bool,
}

pub async fn watch_report(a: WatchArgs) -> Result<()> {
    let status = match a.from_hook {
        Some(HookSource::Claude) => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            let v: serde_json::Value = serde_json::from_str(&s).context("parsing hook JSON")?;
            SessionStatus::from_claude_hook(&v).context("hook payload has no session_id")?
        }
        None => SessionStatus {
            session_id: a.session.unwrap_or_default(),
            agent: a.agent,
            state: match a.state.expect("required by clap") {
                StateArg::Running => SessionState::Running,
                StateArg::Blocked => SessionState::Blocked,
                StateArg::Idle => SessionState::Idle,
                StateArg::Exited => SessionState::Exited,
            },
            tmux_pane: std::env::var("TMUX_PANE").ok(),
            cwd: std::env::current_dir()
                .ok()
                .map(|d| d.display().to_string()),
            message: a.message,
            updated_at: chrono::Utc::now().timestamp(),
        },
    };
    match ipc::send(&status).await {
        Err(_) if a.quiet => Ok(()),
        r => r,
    }
}

#[derive(Args)]
pub struct SyncArgs {
    /// Create (or clone) the sync repo.
    #[arg(long)]
    init: bool,
    /// Remote to clone from, or to store as `sync_remote`.
    #[arg(long)]
    remote: Option<String>,
    /// Replace local config with the repo's `config/` (each file is backed up first).
    #[arg(long)]
    import: bool,
}

pub async fn sync(a: SyncArgs) -> Result<()> {
    let (store, mut cfg) = load()?;
    let repo = SyncRepo::standard(&NativeRunner);
    if let Some(r) = &a.remote {
        cfg.sync_remote = Some(r.clone());
        store.write_key("sync_remote", &cfg.sync_remote)?;
    }
    if a.init || !repo.is_initialized() {
        if !a.init {
            bail!(
                "no sync repo at {}; run `tether sync --init [--remote URL]`",
                repo.dir.display()
            );
        }
        repo.ensure(cfg.sync_remote.as_deref()).await?;
        println!("sync repo ready at {}", repo.dir.display());
    }
    repo.pull().await?;
    if a.import {
        let n = repo.import_config(&store)?;
        println!("imported {n} config keys");
    } else {
        repo.export_config(&store)?;
    }
    let snap = usage::collect(chrono::Utc::now());
    snap.save()?;
    repo.write_usage(&snap.local_record())?;
    let committed = repo
        .commit_and_push(&format!("sync: {}", snap.hostname))
        .await?;
    println!(
        "{}",
        if committed {
            "synced changes"
        } else {
            "nothing to sync"
        }
    );
    Ok(())
}

pub fn tools() -> Result<()> {
    println!("Tools:");
    for t in tools::scan() {
        let loc = match &t.location {
            Some(Location::Path(p)) => p.display().to_string(),
            Some(Location::MiseShim(p)) => format!("{} (mise)", p.display()),
            Some(Location::Desktop(p)) => format!("{} (desktop)", p.display()),
            None => match &t.install {
                Some(Install::Web(url)) => format!("not installed, see {url}"),
                Some(i) => format!(
                    "not installed, install with `{}`",
                    i.argv().unwrap_or_default().join(" ")
                ),
                None => "not installed".into(),
            },
        };
        let auth = match t.auth {
            AuthState::SignedIn if t.installed() => " [signed in]",
            AuthState::SignedOut if t.installed() => " [signed out]",
            _ => "",
        };
        println!("  {:<12} {loc}{auth}", t.display_name);
    }
    println!("Terminals:");
    let (_, cfg) = load()?;
    for t in terminal::detect() {
        let mark = if t.binary == cfg.terminal.binary {
            " (configured)"
        } else {
            ""
        };
        println!("  {}{mark}", t.binary);
    }
    Ok(())
}

pub async fn models(refresh: bool) -> Result<()> {
    let (_, cfg) = load()?;
    let cache = match (refresh, ModelCache::load()) {
        (false, Some(c)) => c,
        _ => {
            let c = providers::discover_all(&cfg.providers).await;
            c.save()?;
            c
        }
    };
    for p in &cache.providers {
        match &p.error {
            Some(e) => println!("{}: unavailable ({e})", p.provider),
            None => {
                println!("{}: {} models", p.provider, p.models.len());
                for m in &p.models {
                    let extra: Vec<&str> = [m.parameter_size.as_deref(), m.quantization.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect();
                    if extra.is_empty() {
                        println!("  {}", m.id);
                    } else {
                        println!("  {} ({})", m.id, extra.join(", "));
                    }
                }
            }
        }
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum SecretCommand {
    /// Store an API key for a provider. Reads the key from stdin.
    Set { provider: String },
    /// Show whether a key is stored (never prints the key).
    Status { provider: String },
    /// Remove a stored key.
    Delete { provider: String },
}

pub async fn secret(cmd: SecretCommand) -> Result<()> {
    match cmd {
        SecretCommand::Set { provider } => {
            if std::io::stdin().is_terminal() {
                eprintln!("Paste the API key for {provider}, then press Enter and Ctrl-D:");
            }
            let mut key = String::new();
            std::io::stdin().read_to_string(&mut key)?;
            let key = key.trim();
            if key.is_empty() {
                bail!("no key given");
            }
            secrets::set(&provider, key).await?;
            println!("stored key for {provider}");
        }
        SecretCommand::Status { provider } => {
            let stored = secrets::get(&provider).await?.is_some();
            println!(
                "{provider}: {}",
                if stored { "key stored" } else { "no key" }
            );
        }
        SecretCommand::Delete { provider } => {
            secrets::delete(&provider).await?;
            println!("deleted key for {provider}");
        }
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum ConfigCommand {
    /// Print the config directory.
    Path,
    /// Print the effective config as RON.
    Show,
    /// Write the effective config (defaults for any missing keys) to disk.
    Init,
}

pub fn config(cmd: ConfigCommand) -> Result<()> {
    let (store, cfg) = load()?;
    match cmd {
        ConfigCommand::Path => println!("{}", store.dir().display()),
        ConfigCommand::Show => {
            println!(
                "{}",
                ron::ser::to_string_pretty(&cfg, ron::ser::PrettyConfig::default())?
            )
        }
        ConfigCommand::Init => {
            store.save(&cfg)?;
            println!("wrote {}", store.dir().display());
        }
    }
    Ok(())
}

use std::time::Duration;

use cosmic::app::{Core, Task};
use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::window::Id;
use cosmic::iced::{Alignment, Length, Rectangle, Subscription};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::widget::{self, Column, Row, divider, dropdown::popup_dropdown, mouse_area, text};
use cosmic::{Element, surface};
use space_tether_common::config::{Config, ConfigStore};
use space_tether_common::guardrails::Trigger;
use space_tether_common::runner::NativeRunner;
use space_tether_common::usage::{ProviderUsage, UsageSnapshot};
use space_tether_common::{launch, paths, tools};

use crate::watch;

const BUILD_APPLET_PROMPT: &str =
    "Use the libcosmic-applet-dev skill to help me scaffold a new COSMIC panel applet.";

pub struct Applet {
    core: Core,
    popup: Option<Id>,
    store: ConfigStore,
    config: Config,
    usage: Option<UsageSnapshot>,
    /// Names and display names of agents whose CLI is installed.
    agents: Vec<(String, String)>,
    agent_labels: Vec<String>,
    syncing: bool,
    error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Message {
    PopupClosed(Id),
    Surface(surface::Action<Message>),
    Reload,
    Tick,
    SetDefault(usize),
    LaunchDefault,
    BuildApplet,
    SyncNow,
    SyncDone(Result<(), String>),
    Configure,
}

impl Applet {
    fn reload(&mut self) {
        match self.store.load() {
            Ok(c) => {
                self.config = c;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Config error: {e:#}")),
        }
        self.usage = UsageSnapshot::load();
        self.agents = self
            .config
            .agents
            .iter()
            .filter(|a| {
                let bin = a.command.first().map(String::as_str).unwrap_or_default();
                tools::find(&a.name)
                    .map(|spec| tools::status(spec).installed())
                    .unwrap_or_else(|| paths::which(bin).is_some())
            })
            .map(|a| (a.name.clone(), a.display_name.clone()))
            .collect();
        self.agent_labels = self.agents.iter().map(|(_, d)| d.clone()).collect();
    }

    fn launch(&mut self, prompt: Option<&str>) {
        let dir = paths::expand_tilde(&self.config.fallback_workdir);
        let dir = if dir.is_dir() { dir } else { paths::home() };
        let res = launch::plan(&self.config, None, &dir, prompt, Trigger::Interactive)
            .and_then(|plan| launch::spawn(&NativeRunner, &plan));
        if let Err(e) = res {
            self.error = Some(format!("{e:#}"));
        }
    }

    fn spawn_detached(&mut self, argv: &[&str]) {
        let res = std::process::Command::new(argv[0])
            .args(&argv[1..])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Err(e) = res {
            self.error = Some(format!("Could not start {}: {e}", argv[0]));
        }
    }

    fn default_agent_label(&self) -> String {
        self.config
            .default_agent_profile()
            .map(|a| a.display_name.clone())
            .unwrap_or_else(|| self.config.default_agent.clone())
    }

    fn tooltip(&self) -> String {
        let mut lines = vec![format!("Space Tether: {}", self.default_agent_label())];
        if let Some(u) = &self.usage {
            for p in &u.providers {
                let mut s = format!("{}: {}", p.provider, tokens(p.tokens_today));
                if let Some(f) = p.session_fraction {
                    s.push_str(&format!(", 5h {:.0}%", f * 100.0));
                }
                if let Some(f) = p.weekly_fraction {
                    s.push_str(&format!(", week {:.0}%", f * 100.0));
                }
                lines.push(s);
            }
        }
        lines.join("\n")
    }
}

fn tokens(n: u64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M tokens today", n as f64 / 1e6),
        n if n >= 1_000 => format!("{:.1}k tokens today", n as f64 / 1e3),
        n => format!("{n} tokens today"),
    }
}

fn ago(ts: i64) -> String {
    let mins = (chrono::Utc::now().timestamp() - ts).max(0) / 60;
    match mins {
        0 => "just now".into(),
        1..=59 => format!("{mins} min ago"),
        m => format!("{} h ago", m / 60),
    }
}

fn resets_in(ts: Option<i64>) -> String {
    let Some(ts) = ts else { return String::new() };
    let secs = ts - chrono::Utc::now().timestamp();
    if secs <= 0 {
        return String::new();
    }
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    match (h / 24, h) {
        (d, _) if d >= 1 => format!(" · resets in {d}d {}h", h % 24),
        (_, 0) => format!(" · resets in {m}m"),
        _ => format!(" · resets in {h}h {m}m"),
    }
}

fn quota_bar<'a>(label: &str, fraction: f32, resets_at: Option<i64>) -> Element<'a, Message> {
    Column::new()
        .spacing(4)
        .push(text::caption(format!(
            "{label}: {:.0}%{}",
            fraction * 100.0,
            resets_in(resets_at)
        )))
        .push(
            widget::progress_bar::determinate_linear(fraction.clamp(0.0, 1.0)).width(Length::Fill),
        )
        .into()
}

fn provider_card(p: &ProviderUsage) -> Element<'_, Message> {
    let title = match p.provider.as_str() {
        "claude" => "Claude Code",
        "codex" => "Codex",
        other => other,
    };
    let mut col = Column::new().spacing(6).push(
        Row::new()
            .align_y(Alignment::Center)
            .push(text::heading(title))
            .push(widget::space::horizontal())
            .push(text::caption(tokens(p.tokens_today))),
    );
    if let Some(e) = &p.error {
        col = col.push(text::caption(format!("Unavailable: {e}")));
    }
    if let Some(f) = p.session_fraction {
        col = col.push(quota_bar("5-hour", f, p.session_resets_at));
    }
    if let Some(f) = p.weekly_fraction {
        col = col.push(quota_bar("Weekly", f, p.weekly_resets_at));
    }
    if p.session_fraction.is_none() && p.weekly_fraction.is_none() && p.error.is_none() {
        col = col.push(text::caption(format!(
            "{} tokens in the last 5 hours. No limit data in local logs.",
            p.tokens_last_5h
        )));
    }
    padded_control(col).into()
}

impl cosmic::Application for Applet {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "io.github.jemraider21.SpaceTether.Applet";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: ()) -> (Self, Task<Message>) {
        let mut app = Self {
            core,
            popup: None,
            store: ConfigStore::standard(),
            config: Config::default(),
            usage: None,
            agents: Vec::new(),
            agent_labels: Vec::new(),
            syncing: false,
            error: None,
        };
        app.reload();
        (app, Task::none())
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            watch::files(self.store.dir().to_path_buf(), paths::usage_file())
                .map(|()| Message::Reload),
            cosmic::iced::time::every(Duration::from_secs(60)).map(|_| Message::Tick),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Surface(a) => return cosmic::task::message(cosmic::Action::Surface(a)),
            Message::Reload => self.reload(),
            Message::Tick => {}
            Message::SetDefault(i) => {
                if let Some((name, _)) = self.agents.get(i).cloned() {
                    self.config.default_agent = name;
                    if let Err(e) = self
                        .store
                        .write_key("default_agent", &self.config.default_agent)
                    {
                        self.error = Some(format!("{e:#}"));
                    }
                }
            }
            Message::LaunchDefault => self.launch(None),
            Message::BuildApplet => self.launch(Some(BUILD_APPLET_PROMPT)),
            Message::SyncNow => {
                self.syncing = true;
                return cosmic::task::future(async {
                    let res = match tokio::process::Command::new("tether")
                        .arg("usage-sync")
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::piped())
                        .output()
                        .await
                    {
                        Ok(out) if out.status.success() => Ok(()),
                        Ok(out) => Err(String::from_utf8_lossy(&out.stderr).trim().to_string()),
                        // `tether` isn't on PATH: collect in-process instead (no Git sync).
                        Err(_) => tokio::task::spawn_blocking(|| {
                            space_tether_common::usage::collect(chrono::Utc::now())
                                .save()
                                .map_err(|e| format!("{e:#}"))
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string())),
                    };
                    cosmic::Action::App(Message::SyncDone(res))
                });
            }
            Message::SyncDone(res) => {
                self.syncing = false;
                self.error = res.err().map(|e| format!("Sync failed: {e}"));
                self.reload();
            }
            Message::Configure => self.spawn_detached(&["space-tether-app", "--page", "agents"]),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let have_popup = self.popup;
        let btn = self
            .core
            .applet
            .icon_button("utilities-terminal-symbolic")
            .on_press_with_rectangle(move |offset, bounds| {
                if let Some(id) = have_popup {
                    Message::Surface(destroy_popup(id))
                } else {
                    Message::Surface(app_popup::<Applet>(
                        |_| Default::default(),
                        move |state: &mut Applet| {
                            state.reload();
                            let new_id = Id::unique();
                            state.popup = Some(new_id);
                            let mut settings = state.core.applet.get_popup_settings(
                                state.core.main_window_id().unwrap(),
                                new_id,
                                None,
                                None,
                                None,
                            );
                            settings.positioner.anchor_rect = Rectangle {
                                x: (bounds.x - offset.x) as i32,
                                y: (bounds.y - offset.y) as i32,
                                width: bounds.width as i32,
                                height: bounds.height as i32,
                            };
                            settings
                        },
                        Some(Box::new(|state: &Applet| {
                            Element::from(state.core.applet.popup_container(state.popup_content()))
                                .map(cosmic::Action::App)
                        })),
                    ))
                }
            });
        let btn = mouse_area(btn).on_middle_press(Message::LaunchDefault);
        self.core
            .applet
            .applet_tooltip::<Message>(
                btn,
                self.tooltip(),
                self.popup.is_some(),
                Message::Surface,
                None,
            )
            .into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        text("").into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

impl Applet {
    fn popup_content(&self) -> Element<'_, Message> {
        let selected = self
            .agents
            .iter()
            .position(|(n, _)| *n == self.config.default_agent);
        let switcher = Row::new()
            .align_y(Alignment::Center)
            .spacing(8)
            .push(text::body("Default agent"))
            .push(widget::space::horizontal())
            .push(popup_dropdown(
                &self.agent_labels,
                selected,
                Message::SetDefault,
                self.popup.unwrap_or(Id::NONE),
                Message::Surface,
                |m| m,
            ));

        let mut content = Column::new()
            .padding([8, 0])
            .spacing(4)
            .push(padded_control(switcher))
            .push(padded_control(divider::horizontal::default()));

        match &self.usage {
            Some(u) if !u.providers.is_empty() => {
                for p in &u.providers {
                    content = content.push(provider_card(p));
                }
                content = content.push(padded_control(text::caption(format!(
                    "Updated {}",
                    ago(u.taken_at)
                ))));
            }
            _ => {
                content = content.push(padded_control(text::caption(
                    "No usage data yet. Press Sync Now.",
                )));
            }
        }
        if let Some(e) = &self.error {
            content = content.push(padded_control(text::caption(e.clone())));
        }

        let sync_label = if self.syncing {
            "Syncing…"
        } else {
            "Sync Now"
        };
        let sync = menu_button(text::body(sync_label))
            .on_press_maybe((!self.syncing).then_some(Message::SyncNow));
        content
            .push(padded_control(divider::horizontal::default()))
            .push(
                menu_button(text::body(format!("Launch {}", self.default_agent_label())))
                    .on_press(Message::LaunchDefault),
            )
            .push(sync)
            .push(menu_button(text::body("Build Applet")).on_press(Message::BuildApplet))
            .push(menu_button(text::body("Configure…")).on_press(Message::Configure))
            .into()
    }
}

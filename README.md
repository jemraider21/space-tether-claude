# Space Tether

First-class agentic workflows, panel applets, crash diagnosis and multi-provider
model management for [COSMIC Desktop](https://system76.com/cosmic).

> **Status:** Phase 2. The `tether` CLI and the panel applet work; the desktop hub, watch applet and crash daemon are still placeholders.
> See the full [specification](docs/space-tether-spec.pdf).

## Workspace layout

| Path | Purpose |
| --- | --- |
| `crates/space-tether-common` | Shared config schemas (RON), `UsageSnapshot`, IPC contracts, tool registry |
| `crates/space-tether-core` | `tether` CLI: launcher, prompt runner, usage poller, skill linker |
| `crates/space-tether-app` | libcosmic desktop hub and settings app |
| `crates/space-tether-applet` | Panel applet: usage popup and quick launcher |
| `crates/space-tether-watch` | Panel applet: blocked-session badge via Unix socket |
| `crates/space-tether-crash` | systemd `--user` daemon: coredump watcher and notification handoff |
| `skills/` | Portable agent skills (Markdown and helper scripts) |
| `systemd/` | User units for usage polling and crash watching |

## Building

Requires a recent stable Rust toolchain (edition 2024).

```sh
cargo build
cargo test
cargo run -p space-tether-core -- --help   # the `tether` CLI
```

## Install

```sh
just install    # binaries to ~/.local/bin, applet entry, systemd user units
systemctl --user enable --now space-tether-usage-sync.timer   # poll usage every 15 minutes
```

Then add **Space Tether** in COSMIC Settings > Desktop > Panel > Configure panel applets.
`just uninstall` removes everything again.

## Panel applet

Left-click opens a popup with a default-agent switcher, 5-hour and weekly quota bars, token
counts, and Launch, Sync Now, Build Applet and Configure… actions. Middle-click launches the
default agent in your terminal. The applet watches its config keys and `usage.json`, so changes
from the CLI or the timer show up immediately.

## The `tether` CLI

| Command | What it does |
| --- | --- |
| `tether launch [-a agent] [-p prompt] [--automated] [--dry-run]` | Open an agent in the configured terminal, applying guardrails |
| `tether prompt "<text>" [-a agent]` | Run a one-shot prompt through the agent's headless mode, streaming output |
| `tether default [name]` | Show or set the default agent |
| `tether usage-sync` | Parse agent session logs and atomically write `$XDG_CACHE_HOME/space-tether/usage.json` |
| `tether skills sync [--source dir]` | Symlink `skills/` into `~/.claude/skills`, `~/.codex/skills` and OpenCode's skills dir |
| `tether watch-report --from-hook claude` | Forward a Claude Code hook event to `space-tether-watch` |
| `tether sync [--init] [--remote url] [--import]` | Sync config, skills and per-machine usage through a Git repo |
| `tether tools` | Show installed agent CLIs, local servers and terminals, sign-in state and install commands |
| `tether models [--refresh]` | Discover models from Ollama, LM Studio and cloud providers |
| `tether secret set\|status\|delete <provider>` | Manage API keys in the Secret Service (keys are never written to config) |
| `tether config path\|show\|init` | Inspect or initialise the RON config under `~/.config/cosmic/io.github.jemraider21.SpaceTether/v1/` |

Usage today comes from local session logs. Codex logs include its rate-limit windows, so its
5-hour and weekly bars are real; Claude Code logs only include token counts.

### Blocked-session reporting from Claude Code

Add hooks to `~/.claude/settings.json` so the watch applet learns when a session is waiting on you:

```json
{
  "hooks": {
    "Notification": [{ "hooks": [{ "type": "command", "command": "tether watch-report --from-hook claude --quiet" }] }],
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "tether watch-report --from-hook claude --quiet" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "tether watch-report --from-hook claude --quiet" }] }]
  }
}
```

## Roadmap

1. **Foundation:** `space-tether-common` and `tether` CLI (RON config, `CommandRunner`, oo7 secrets, terminal/guardrail profiles, Git sync, provider discovery).
2. **Panel centerpiece:** `space-tether-applet` and the 15-minute `usage-sync` timer.
3. **Desktop hub:** `space-tether-app` with sidebar views, built-in chat, model picker, guardrails and tool installers.
4. **Automation:** `skills/` pack, `space-tether-crash`, and `space-tether-watch`.

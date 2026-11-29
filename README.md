# Space Tether

First-class agentic workflows, panel applets, crash diagnosis and multi-provider
model management for [COSMIC Desktop](https://system76.com/cosmic).

> **Status:** early scaffold. Crates compile but most functionality is stubbed.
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

## Roadmap

1. **Foundation:** `space-tether-common` and `tether` CLI (RON config, `CommandRunner`, oo7 secrets, terminal/guardrail profiles, Git sync, provider discovery).
2. **Panel centerpiece:** `space-tether-applet` and the 15-minute `usage-sync` timer.
3. **Desktop hub:** `space-tether-app` with sidebar views, built-in chat, model picker, guardrails and tool installers.
4. **Automation:** `skills/` pack, `space-tether-crash`, and `space-tether-watch`.

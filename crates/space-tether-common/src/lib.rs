//! Shared foundation for every Space Tether component.
//!
//! All configuration schemas, IPC contracts and provider logic live here so the
//! CLI, desktop hub, panel applets and crash daemon stay strictly in sync.

pub mod agents;
pub mod config;
pub mod guardrails;
pub mod ipc;
pub mod launch;
pub mod paths;
pub mod providers;
pub mod ron_safety;
pub mod runner;
pub mod secrets;
pub mod skills;
pub mod sync;
pub mod terminal;
pub mod tools;
pub mod usage;

/// Reverse-DNS application ID. Final ID still to be confirmed before Flathub submission.
pub const APP_ID: &str = "io.github.jemraider21.SpaceTether";

/// Version of the cosmic-config schema (`~/.config/cosmic/<APP_ID>/v<N>/`).
pub const CONFIG_VERSION: u64 = 1;

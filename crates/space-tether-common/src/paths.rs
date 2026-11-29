//! Well-known filesystem locations.

use std::env;
use std::path::PathBuf;

pub const WATCH_SOCKET_NAME: &str = "space-tether-watch.sock";

fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// `$XDG_CACHE_HOME/space-tether/usage.json`
pub fn usage_file() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".cache"))
        .join("space-tether/usage.json")
}

/// `$XDG_RUNTIME_DIR/space-tether-watch.sock`
pub fn watch_socket() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join(WATCH_SOCKET_NAME)
}

/// `~/.local/share/space-tether/sync/` — Git repo for multi-machine sync.
pub fn sync_repo() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"))
        .join("space-tether/sync")
}

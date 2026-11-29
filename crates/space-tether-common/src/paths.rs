//! Well-known filesystem locations (XDG base directories).

use std::env;
use std::path::{Path, PathBuf};

pub const WATCH_SOCKET_NAME: &str = "space-tether-watch.sock";

pub fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(fallback))
}

pub fn config_home() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

pub fn cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache").join("space-tether")
}

pub fn data_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("space-tether")
}

pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("space-tether")
}

/// `$XDG_CACHE_HOME/space-tether/usage.json`
pub fn usage_file() -> PathBuf {
    cache_dir().join("usage.json")
}

/// `$XDG_CACHE_HOME/space-tether/models.json`
pub fn models_cache() -> PathBuf {
    cache_dir().join("models.json")
}

/// `$XDG_RUNTIME_DIR/space-tether-watch.sock`
pub fn watch_socket() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join(WATCH_SOCKET_NAME)
}

/// `~/.local/share/space-tether/sync/`: Git repo for multi-machine sync.
pub fn sync_repo() -> PathBuf {
    data_dir().join("sync")
}

/// Expand a leading `~` or `~/` to `$HOME`.
pub fn expand_tilde(p: &str) -> PathBuf {
    if p == "~" {
        home()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home().join(rest)
    } else {
        PathBuf::from(p)
    }
}

/// The machine's hostname, used for per-machine sync records.
pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .or_else(|_| std::fs::read_to_string("/etc/hostname"))
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "localhost".into())
}

/// Find an executable on `$PATH`.
pub fn which(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        let p = Path::new(program);
        return is_executable(p).then(|| p.to_path_buf());
    }
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(program))
        .find(|p| is_executable(p))
}

pub fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

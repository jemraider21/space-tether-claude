//! Newline-delimited JSON messages sent to `space-tether-watch` over
//! `$XDG_RUNTIME_DIR/space-tether-watch.sock`.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::AsyncWriteExt;

use crate::paths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    /// Waiting on the user: a question or a tool-approval prompt.
    Blocked,
    Idle,
    Exited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStatus {
    pub session_id: String,
    pub agent: String,
    pub state: SessionState,
    /// tmux pane id (e.g. `%3`) used to focus the session.
    #[serde(default)]
    pub tmux_pane: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    /// Short human-readable detail, e.g. the approval being requested.
    #[serde(default)]
    pub message: Option<String>,
    /// Unix timestamp of this update.
    pub updated_at: i64,
}

impl SessionStatus {
    /// Encode as a single NDJSON line (including the trailing newline).
    pub fn to_line(&self) -> serde_json::Result<String> {
        let mut s = serde_json::to_string(self)?;
        s.push('\n');
        Ok(s)
    }

    pub fn from_line(line: &str) -> serde_json::Result<Self> {
        serde_json::from_str(line.trim_end())
    }

    /// Build a status from a Claude Code hook's stdin payload.
    pub fn from_claude_hook(hook: &Value) -> Option<Self> {
        let event = hook.get("hook_event_name")?.as_str()?;
        let state = match event {
            "Notification" | "PermissionRequest" => SessionState::Blocked,
            "Stop" | "SubagentStop" => SessionState::Idle,
            "SessionEnd" => SessionState::Exited,
            _ => SessionState::Running,
        };
        let s = |k: &str| hook.get(k).and_then(Value::as_str).map(str::to_string);
        Some(Self {
            session_id: s("session_id")?,
            agent: "claude".into(),
            state,
            tmux_pane: std::env::var("TMUX_PANE").ok(),
            cwd: s("cwd"),
            message: s("message"),
            updated_at: chrono::Utc::now().timestamp(),
        })
    }
}

/// Send one status update to the watch applet's socket.
pub async fn send(status: &SessionStatus) -> Result<()> {
    let path = paths::watch_socket();
    let mut stream = tokio::net::UnixStream::connect(&path)
        .await
        .with_context(|| format!("connecting to {}", path.display()))?;
    stream.write_all(status.to_line()?.as_bytes()).await?;
    stream.shutdown().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn claude_notification_is_blocked() {
        let hook = json!({"hook_event_name": "Notification", "session_id": "abc",
            "cwd": "/w", "message": "Claude needs your permission to use Bash"});
        let s = SessionStatus::from_claude_hook(&hook).unwrap();
        assert_eq!(s.state, SessionState::Blocked);
        assert_eq!(s.session_id, "abc");
        let line = s.to_line().unwrap();
        assert_eq!(SessionStatus::from_line(&line).unwrap(), s);
    }

    #[test]
    fn claude_stop_is_idle() {
        let hook = json!({"hook_event_name": "Stop", "session_id": "abc"});
        assert_eq!(
            SessionStatus::from_claude_hook(&hook).unwrap().state,
            SessionState::Idle
        );
    }
}

//! Newline-delimited JSON messages sent to `space-tether-watch` over
//! `$XDG_RUNTIME_DIR/space-tether-watch.sock`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    Blocked,
    Idle,
    Exited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStatus {
    pub session_id: String,
    pub agent: String,
    pub state: SessionState,
    /// Optional tmux pane target (e.g. `main:1.0`) used to focus the session.
    pub tmux_pane: Option<String>,
    pub cwd: Option<String>,
}

impl SessionStatus {
    /// Encode as a single NDJSON line (including the trailing newline).
    pub fn to_line(&self) -> serde_json::Result<String> {
        let mut s = serde_json::to_string(self)?;
        s.push('\n');
        Ok(s)
    }
}

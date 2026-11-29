//! Usage tracking. `tether usage-sync` builds a [`UsageSnapshot`] from each
//! provider independently (a failing collector never blocks the others) and
//! writes it atomically to `$XDG_CACHE_HOME/space-tether/usage.json`.
//!
//! Current collectors parse the agents' local JSONL session logs. Codex logs
//! include its rate-limit windows; Claude Code logs only include token counts,
//! so its quota fractions stay `None` until an official source exists.

use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::Result;
use chrono::{DateTime, Local, NaiveDate, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{paths, ron_safety};

/// How many days of daily history to keep for the burn chart.
pub const HISTORY_DAYS: i64 = 14;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProviderUsage {
    pub provider: String,
    /// Fraction (0.0–1.0) of the rolling 5-hour session limit used.
    pub session_fraction: Option<f32>,
    pub session_resets_at: Option<i64>,
    /// Fraction (0.0–1.0) of the weekly limit used.
    pub weekly_fraction: Option<f32>,
    pub weekly_resets_at: Option<i64>,
    pub tokens_today: u64,
    pub tokens_last_5h: u64,
    /// Tokens per local calendar day, oldest first.
    pub daily: Vec<(NaiveDate, u64)>,
    /// Set when this collector failed; other fields are then defaults.
    pub error: Option<String>,
}

/// One machine's usage, as stored in the sync repo at `usage/<hostname>.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MachineUsage {
    pub hostname: String,
    pub taken_at: i64,
    pub providers: Vec<ProviderUsage>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageSnapshot {
    pub taken_at: i64,
    pub hostname: String,
    pub providers: Vec<ProviderUsage>,
    /// Records from other machines, merged in from the sync repo.
    pub other_machines: Vec<MachineUsage>,
}

impl UsageSnapshot {
    pub fn load() -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(paths::usage_file()).ok()?).ok()
    }

    pub fn save(&self) -> Result<()> {
        ron_safety::atomic_write(&paths::usage_file(), &serde_json::to_vec_pretty(self)?)
    }

    pub fn local_record(&self) -> MachineUsage {
        MachineUsage {
            hostname: self.hostname.clone(),
            taken_at: self.taken_at,
            providers: self.providers.clone(),
        }
    }
}

/// A token event from a session log.
#[derive(Debug, Clone, Copy)]
struct Event {
    at: DateTime<Utc>,
    tokens: u64,
}

#[derive(Debug, Default)]
struct Limits {
    session: Option<(f32, Option<i64>)>,
    weekly: Option<(f32, Option<i64>)>,
}

fn aggregate(
    provider: &str,
    events: &[Event],
    limits: Limits,
    now: DateTime<Utc>,
) -> ProviderUsage {
    let today = now.with_timezone(&Local).date_naive();
    let first = today - chrono::Days::new((HISTORY_DAYS - 1) as u64);
    let mut daily: BTreeMap<NaiveDate, u64> = (0..HISTORY_DAYS)
        .map(|i| (first + chrono::Days::new(i as u64), 0))
        .collect();
    let five_h_ago = now - chrono::Duration::hours(5);
    let mut last_5h = 0;
    for e in events {
        if let Some(d) = daily.get_mut(&e.at.with_timezone(&Local).date_naive()) {
            *d += e.tokens;
        }
        if e.at >= five_h_ago && e.at <= now {
            last_5h += e.tokens;
        }
    }
    ProviderUsage {
        provider: provider.into(),
        session_fraction: limits.session.map(|s| s.0),
        session_resets_at: limits.session.and_then(|s| s.1),
        weekly_fraction: limits.weekly.map(|w| w.0),
        weekly_resets_at: limits.weekly.and_then(|w| w.1),
        tokens_today: daily.get(&today).copied().unwrap_or(0),
        tokens_last_5h: last_5h,
        daily: daily.into_iter().collect(),
        error: None,
    }
}

/// `*.jsonl` files under `dir` modified within the history window.
fn recent_jsonl(dir: &Path) -> Vec<PathBuf> {
    let cutoff = SystemTime::now() - Duration::from_secs(HISTORY_DAYS as u64 * 86_400);
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|e| e == "jsonl")
                && meta.modified().is_ok_and(|m| m >= cutoff)
            {
                out.push(p);
            }
        }
    }
    out
}

fn lines(path: &Path) -> impl Iterator<Item = Value> {
    std::fs::File::open(path)
        .ok()
        .into_iter()
        .flat_map(|f| BufReader::new(f).lines().map_while(Result::ok))
        .filter_map(|l| serde_json::from_str(&l).ok())
}

fn ts(v: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(v.get("timestamp")?.as_str()?)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

fn u(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

/// Claude Code: `~/.claude/projects/**/*.jsonl`, assistant messages carry `message.usage`.
pub fn collect_claude(root: &Path, now: DateTime<Utc>) -> ProviderUsage {
    let mut seen = HashSet::new();
    let mut events = Vec::new();
    for file in recent_jsonl(root) {
        for line in lines(&file) {
            let Some(msg) = line.get("message") else {
                continue;
            };
            let Some(usage) = msg.get("usage") else {
                continue;
            };
            let Some(at) = ts(&line) else { continue };
            // A single API response is logged once per content block; count it once.
            if let Some(id) = msg.get("id").and_then(Value::as_str)
                && !seen.insert(id.to_string())
            {
                continue;
            }
            let tokens = u(usage, "input_tokens")
                + u(usage, "cache_creation_input_tokens")
                + u(usage, "output_tokens");
            events.push(Event { at, tokens });
        }
    }
    aggregate("claude", &events, Limits::default(), now)
}

/// Codex: `~/.codex/sessions/**/*.jsonl`, `token_count` events carry usage and rate limits.
pub fn collect_codex(root: &Path, now: DateTime<Utc>) -> ProviderUsage {
    let mut events = Vec::new();
    let mut latest: Option<(DateTime<Utc>, Value)> = None;
    for file in recent_jsonl(root) {
        for line in lines(&file) {
            let Some(payload) = line.get("payload") else {
                continue;
            };
            if payload.get("type").and_then(Value::as_str) != Some("token_count") {
                continue;
            }
            let Some(at) = ts(&line) else { continue };
            if let Some(last) = payload.pointer("/info/last_token_usage") {
                // Match the Claude collector: exclude cache reads.
                let fresh_input =
                    u(last, "input_tokens").saturating_sub(u(last, "cached_input_tokens"));
                let tokens = fresh_input + u(last, "output_tokens");
                events.push(Event { at, tokens });
            }
            if let Some(rl) = payload.get("rate_limits").filter(|r| !r.is_null())
                && latest.as_ref().is_none_or(|(t, _)| at > *t)
            {
                latest = Some((at, rl.clone()));
            }
        }
    }
    let mut limits = Limits::default();
    if let Some((_, rl)) = latest {
        for key in ["primary", "secondary"] {
            let Some(w) = rl.get(key).filter(|w| !w.is_null()) else {
                continue;
            };
            let pct = w.get("used_percent").and_then(Value::as_f64).unwrap_or(0.0);
            let entry = Some((
                (pct / 100.0) as f32,
                w.get("resets_at").and_then(Value::as_i64),
            ));
            match w.get("window_minutes").and_then(Value::as_u64) {
                Some(m) if m <= 300 => limits.session = entry,
                Some(_) => limits.weekly = entry,
                None => {}
            }
        }
    }
    aggregate("codex", &events, limits, now)
}

/// Merge `usage/*.json` records from the sync repo, excluding this machine.
pub fn read_machine_records(sync_repo: &Path, hostname: &str) -> Vec<MachineUsage> {
    let Ok(entries) = std::fs::read_dir(sync_repo.join("usage")) else {
        return Vec::new();
    };
    let mut out: Vec<MachineUsage> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok())
        .filter(|m: &MachineUsage| m.hostname != hostname)
        .collect();
    out.sort_by(|a, b| a.hostname.cmp(&b.hostname));
    out
}

type Collector = fn(&Path, DateTime<Utc>) -> ProviderUsage;

/// Run every local collector and merge other machines' records.
pub fn collect(now: DateTime<Utc>) -> UsageSnapshot {
    let home = paths::home();
    let hostname = paths::hostname();
    let collectors: [(&str, Collector, PathBuf); 2] = [
        ("claude", collect_claude, home.join(".claude/projects")),
        ("codex", collect_codex, home.join(".codex/sessions")),
    ];
    let providers = collectors
        .into_iter()
        .filter(|(_, _, root)| root.is_dir())
        .map(|(name, f, root)| {
            std::panic::catch_unwind(|| f(&root, now)).unwrap_or_else(|_| ProviderUsage {
                provider: name.into(),
                error: Some("collector panicked".into()),
                ..Default::default()
            })
        })
        .collect();
    UsageSnapshot {
        taken_at: now.timestamp(),
        other_machines: read_machine_records(&paths::sync_repo(), &hostname),
        hostname,
        providers,
    }
}

/// Unix timestamp to local time, for display.
pub fn local_time(ts: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(ts, 0).single()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write(dir: &Path, name: &str, lines: &[&str]) {
        let mut f = std::fs::File::create(dir.join(name)).unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
    }

    #[test]
    fn claude_dedupes_and_sums() {
        let tmp = tempfile::tempdir().unwrap();
        let now = Utc::now();
        let t = now.to_rfc3339();
        let line = format!(
            r#"{{"timestamp":"{t}","message":{{"id":"m1","usage":{{"input_tokens":10,"cache_creation_input_tokens":5,"cache_read_input_tokens":999,"output_tokens":7}}}}}}"#
        );
        write(tmp.path(), "a.jsonl", &[&line, &line, "not json"]);
        let u = collect_claude(tmp.path(), now);
        assert_eq!(u.tokens_today, 22);
        assert_eq!(u.tokens_last_5h, 22);
        assert_eq!(u.daily.len(), HISTORY_DAYS as usize);
    }

    #[test]
    fn codex_rate_limits() {
        let tmp = tempfile::tempdir().unwrap();
        let now = Utc::now();
        let t = now.to_rfc3339();
        let line = format!(
            r#"{{"timestamp":"{t}","payload":{{"type":"token_count","info":{{"last_token_usage":{{"input_tokens":100,"cached_input_tokens":40,"output_tokens":40,"total_tokens":140}}}},"rate_limits":{{"primary":{{"used_percent":25.0,"window_minutes":300,"resets_at":5}},"secondary":{{"used_percent":50.0,"window_minutes":10080,"resets_at":6}}}}}}}}"#
        );
        write(tmp.path(), "s.jsonl", &[&line]);
        let u = collect_codex(tmp.path(), now);
        assert_eq!(u.tokens_today, 100);
        assert_eq!(u.session_fraction, Some(0.25));
        assert_eq!(u.weekly_fraction, Some(0.5));
        assert_eq!(u.weekly_resets_at, Some(6));
    }
}

//! Usage snapshot written atomically to `$XDG_CACHE_HOME/space-tether/usage.json`.

use serde::{Deserialize, Serialize};

/// Quota usage for one provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderUsage {
    pub provider: String,
    /// Fraction (0.0–1.0) of the rolling 5-hour session limit used.
    pub session_fraction: Option<f32>,
    /// Fraction (0.0–1.0) of the weekly limit used.
    pub weekly_fraction: Option<f32>,
    pub tokens_today: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageSnapshot {
    /// Unix timestamp (seconds) when the snapshot was taken.
    pub taken_at: u64,
    pub hostname: String,
    pub providers: Vec<ProviderUsage>,
}

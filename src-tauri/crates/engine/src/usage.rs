// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), packages/provider-core/src/server/usage.ts and packages/provider-core/src/server/usageLimits.ts. Changed by Misty.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    pub input_uncached: u64,
    pub input_cached: u64,
    pub cache_write: u64,
    pub output: u64,
    pub reasoning: u64,
    pub total: u64,
    pub context_used: Option<u64>,
    pub context_window: Option<u64>,
    pub cost_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_total: Option<u64>,
}

impl TokenUsage {
    pub fn from_buckets(
        input_uncached: u64,
        input_cached: u64,
        cache_write: u64,
        output: u64,
        reasoning: u64,
    ) -> Self {
        let mut usage = Self {
            input_uncached,
            input_cached,
            cache_write,
            output,
            reasoning,
            ..Self::default()
        };
        usage.total = usage.computed_total();
        usage
    }

    pub fn computed_total(&self) -> u64 {
        self.input_uncached
            .saturating_add(self.input_cached)
            .saturating_add(self.cache_write)
            .saturating_add(self.output)
    }

    pub fn add(&mut self, other: &TokenUsage) {
        self.input_uncached = self.input_uncached.saturating_add(other.input_uncached);
        self.input_cached = self.input_cached.saturating_add(other.input_cached);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
        self.output = self.output.saturating_add(other.output);
        self.reasoning = self.reasoning.saturating_add(other.reasoning);
        self.total = self.computed_total();
        if other.context_used.is_some() {
            self.context_used = other.context_used;
        }
        if other.context_window.is_some() {
            self.context_window = other.context_window;
        }
        self.cost_usd = match (self.cost_usd, other.cost_usd) {
            (Some(a), Some(b)) => Some(a + b),
            (a, b) => a.or(b),
        };
    }
}

pub fn token_count(value: &serde_json::Value) -> u64 {
    match value {
        serde_json::Value::Number(number) => number
            .as_u64()
            .or_else(|| {
                number
                    .as_f64()
                    .filter(|n| n.is_finite() && *n > 0.0)
                    .map(|n| n.trunc() as u64)
            })
            .unwrap_or(0),
        _ => 0,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextPart {
    pub name: String,
    pub tokens: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextUsage {
    pub used: u64,
    pub window: Option<u64>,
    pub parts: Vec<ContextPart>,
}

pub const KIND_SESSION: &str = "session";
pub const KIND_WEEKLY: &str = "weekly";
pub const KIND_MONTHLY: &str = "monthly";
pub const KIND_OTHER: &str = "other";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitWindow {
    pub id: String,
    pub kind: String,
    pub label: Option<String>,
    pub used_percent: f64,
    pub window_seconds: Option<i64>,
    pub resets_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnavailableReason {
    Unsupported,
    ProbeFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unavailable {
    pub reason: UnavailableReason,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitSnapshot {
    pub checked_at_ms: i64,
    pub windows: Vec<LimitWindow>,
    pub unavailable: Option<Unavailable>,
}

pub fn clamp_percent(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

fn kind_order(kind: &str) -> u8 {
    match kind {
        KIND_SESSION => 0,
        KIND_WEEKLY => 1,
        KIND_MONTHLY => 2,
        _ => 3,
    }
}

pub fn sort_windows(windows: &mut [LimitWindow]) {
    windows.sort_by(|a, b| {
        kind_order(&a.kind)
            .cmp(&kind_order(&b.kind))
            .then_with(|| a.id.cmp(&b.id))
    });
}

impl LimitSnapshot {
    pub fn new(checked_at_ms: i64, windows: Vec<LimitWindow>) -> Self {
        let mut windows: Vec<LimitWindow> = windows
            .into_iter()
            .map(|mut window| {
                window.used_percent = clamp_percent(window.used_percent);
                window
            })
            .collect();
        sort_windows(&mut windows);
        Self {
            checked_at_ms,
            windows,
            unavailable: None,
        }
    }

    pub fn unavailable(
        checked_at_ms: i64,
        reason: UnavailableReason,
        message: Option<String>,
    ) -> Self {
        Self {
            checked_at_ms,
            windows: Vec::new(),
            unavailable: Some(Unavailable { reason, message }),
        }
    }
}

pub fn apply_limits_update(
    previous: Option<&LimitSnapshot>,
    update: &[LimitWindow],
    checked_at_ms: i64,
) -> Option<LimitSnapshot> {
    let unsupported = previous
        .and_then(|snapshot| snapshot.unavailable.as_ref())
        .is_some_and(|unavailable| unavailable.reason == UnavailableReason::Unsupported);
    if update.is_empty() || unsupported {
        return previous.cloned();
    }
    let mut merged: BTreeMap<String, LimitWindow> = previous
        .map(|snapshot| {
            snapshot
                .windows
                .iter()
                .map(|window| (window.id.clone(), window.clone()))
                .collect()
        })
        .unwrap_or_default();
    let mut changed = false;
    for window in update {
        let existing = merged.get(&window.id);
        let mut next = window.clone();
        next.used_percent = clamp_percent(window.used_percent);
        if next.resets_at.is_none() {
            next.resets_at = existing.and_then(|kept| kept.resets_at);
        }
        if next.window_seconds.is_none() {
            next.window_seconds = existing.and_then(|kept| kept.window_seconds);
        }
        if existing != Some(&next) {
            merged.insert(next.id.clone(), next);
            changed = true;
        }
    }
    if let (false, Some(previous)) = (changed, previous) {
        return Some(previous.clone());
    }
    let mut windows: Vec<LimitWindow> = merged.into_values().collect();
    sort_windows(&mut windows);
    Some(LimitSnapshot {
        checked_at_ms,
        windows,
        unavailable: previous.and_then(|snapshot| snapshot.unavailable.clone()),
    })
}

pub fn resolve_after_probe(
    published: Option<&LimitSnapshot>,
    probed: Option<&LimitSnapshot>,
) -> Option<LimitSnapshot> {
    let failed = probed
        .and_then(|snapshot| snapshot.unavailable.as_ref())
        .is_some_and(|unavailable| unavailable.reason == UnavailableReason::ProbeFailed);
    if let Some(published) = published.filter(|published| published.unavailable.is_none()) {
        if failed {
            return Some(published.clone());
        }
        if let Some(probed) = probed.filter(|probed| probed.unavailable.is_none()) {
            if published.checked_at_ms > probed.checked_at_ms {
                return Some(LimitSnapshot {
                    checked_at_ms: published.checked_at_ms,
                    windows: published.windows.clone(),
                    unavailable: None,
                });
            }
        }
    }
    probed.cloned()
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;

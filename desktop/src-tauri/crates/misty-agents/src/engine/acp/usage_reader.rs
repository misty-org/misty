use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::usage::{TokenUsage, Unavailable, UnavailableReason};

pub const GROK_FIELDS: &[&str] = &[
    "inputTokens",
    "outputTokens",
    "cachedReadTokens",
    "cacheCreationTokens",
    "reasoningTokens",
    "totalTokens",
    "modelCalls",
    "turnCount",
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub numbers: BTreeMap<String, u64>,
}

impl Counts {
    pub fn of(value: &Value, allowed: &[&str]) -> Self {
        let mut numbers = BTreeMap::new();
        if let Some(fields) = value.as_object() {
            for key in allowed {
                if let Some(number) = fields.get(*key).and_then(Value::as_u64) {
                    numbers.insert((*key).to_owned(), number);
                }
            }
        }
        Self { numbers }
    }

    pub fn get(&self, key: &str) -> u64 {
        self.numbers.get(key).copied().unwrap_or(0)
    }

    pub fn tokens(&self) -> TokenUsage {
        let input = self.get("inputTokens");
        let cached = self.get("cachedReadTokens");
        let write = self.get("cacheCreationTokens");
        TokenUsage::from_buckets(
            input.saturating_sub(cached).saturating_sub(write),
            cached,
            write,
            self.get("outputTokens"),
            self.get("reasoningTokens"),
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUsage {
    pub session: Counts,
    pub turns: Vec<Counts>,
}

pub fn parse_grok_usage(text: &str) -> Option<SessionUsage> {
    let value: Value = serde_json::from_str(text).ok()?;
    let session = Counts::of(&value["session"], GROK_FIELDS);
    let turns = value["turns"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|turn| Counts::of(turn, GROK_FIELDS))
        .collect();
    Some(SessionUsage { session, turns })
}

fn safe_session(session: &str) -> bool {
    !session.is_empty()
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads only Grok's own usage.json for one session, a file of numbers, in Grok's home"
)]
pub fn grok_usage(home: &Path, session: &str) -> Result<SessionUsage, Unavailable> {
    let missing = |message: &str| Unavailable {
        reason: UnavailableReason::ProbeFailed,
        message: Some(message.to_owned()),
    };
    if !safe_session(session) {
        return Err(missing("That isn't a Grok session."));
    }
    let folders = std::fs::read_dir(home.join("sessions"))
        .map_err(|_| missing("Grok has no sessions here."))?;
    for folder in folders.flatten() {
        let file = folder.path().join(session).join("usage.json");
        if let Ok(text) = std::fs::read_to_string(&file) {
            return parse_grok_usage(&text)
                .ok_or_else(|| missing("Grok's usage file can't be read."));
        }
    }
    Err(missing("Grok hasn't recorded this session's usage yet."))
}

pub fn agy_usage(_home: &Path, _session: &str) -> Result<SessionUsage, Unavailable> {
    Err(Unavailable {
        reason: UnavailableReason::Unsupported,
        message: None,
    })
}

#[cfg(test)]
#[path = "usage_reader_tests.rs"]
mod tests;

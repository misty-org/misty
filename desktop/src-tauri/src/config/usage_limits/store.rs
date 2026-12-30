use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use super::{clamp_f64, Credits, LimitWindow, ProviderId, ResetCredit, ResetCredits};

pub const CACHE_TTL_MS: i64 = 60_000;
pub const REFRESH_MIN_INTERVAL_MS: i64 = 20_000;
const SNAPSHOT_KEY: &str = "usage_limits.snapshot";
const SNAPSHOT_VERSION: u32 = 1;
const MAX_PERSISTED_WINDOWS: usize = 16;
const MAX_PERSISTED_RESET_CREDITS: usize = 16;
const MAX_PERSISTED_TEXT: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoodData {
    pub plan: Option<String>,
    pub windows: Vec<LimitWindow>,
    #[serde(default)]
    pub credits: Option<Credits>,
    #[serde(default)]
    pub using_overage: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_credits: Option<ResetCredits>,
    pub fetched_at: i64,
}

#[derive(Debug, Default)]
pub struct LookupState {
    pub last_result: Option<(super::ProviderLimits, i64)>,
}

pub struct Slot {
    pub state: tokio::sync::Mutex<LookupState>,
    pub generation: AtomicU64,
}

impl Slot {
    fn new() -> Self {
        Self {
            state: tokio::sync::Mutex::new(LookupState::default()),
            generation: AtomicU64::new(0),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn bump(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}

pub struct Store {
    slots: [Slot; ProviderId::COUNT],
    snapshot: parking_lot::Mutex<Snapshot>,
}

impl Store {
    pub fn new(persist: bool) -> Self {
        Self {
            slots: std::array::from_fn(|_| Slot::new()),
            snapshot: parking_lot::Mutex::new(Snapshot {
                persist,
                loaded: !persist,
                entries: BTreeMap::new(),
            }),
        }
    }

    pub fn slot(&self, provider: ProviderId) -> &Slot {
        &self.slots[provider.index()]
    }

    pub fn last_good(&self, provider: ProviderId) -> Option<GoodData> {
        self.last_good_key(provider.as_str())
    }

    pub fn last_good_key(&self, id: &str) -> Option<GoodData> {
        self.snapshot.lock().get(id)
    }

    pub fn replace(&self, provider: ProviderId, good: &GoodData) {
        self.replace_key(provider.as_str(), good);
    }

    pub fn replace_key(&self, id: &str, good: &GoodData) {
        self.snapshot.lock().put(id, good.clone());
    }

    pub fn merge(
        &self,
        provider: ProviderId,
        windows: Vec<LimitWindow>,
        plan: Option<String>,
        credits: Option<Credits>,
        using_overage: Option<bool>,
        reset_credits: Option<ResetCredits>,
        now: i64,
    ) {
        let mut snapshot = self.snapshot.lock();
        let mut good = snapshot.get(provider.as_str()).unwrap_or(GoodData {
            plan: None,
            windows: Vec::new(),
            credits: None,
            using_overage: None,
            reset_credits: None,
            fetched_at: now,
        });
        for window in windows {
            match good.windows.iter_mut().find(|w| w.id == window.id) {
                Some(existing) => *existing = window,
                None => good.windows.push(window),
            }
        }
        good.windows
            .sort_by_key(|w| super::codex::kind_rank(&w.kind));
        good.plan = plan.or(good.plan);
        good.credits = credits.or(good.credits);
        good.using_overage = using_overage.or(good.using_overage);
        good.reset_credits = reset_credits.or(good.reset_credits);
        good.fetched_at = now;
        snapshot.put(provider.as_str(), good);
    }
}

#[derive(Serialize, Deserialize)]
struct SnapshotRow {
    version: u32,
    #[serde(default)]
    providers: BTreeMap<String, GoodData>,
}

struct Snapshot {
    persist: bool,
    loaded: bool,
    entries: BTreeMap<String, GoodData>,
}

impl Snapshot {
    fn get(&mut self, id: &str) -> Option<GoodData> {
        self.ensure_loaded();
        self.entries.get(id).cloned()
    }

    fn put(&mut self, id: &str, good: GoodData) {
        self.ensure_loaded();
        self.entries.insert(id.to_string(), sanitize(good));
        if !self.persist {
            return;
        }
        let row = SnapshotRow {
            version: SNAPSHOT_VERSION,
            providers: self.entries.clone(),
        };
        if let Err(error) = crate::config::support::save_value(SNAPSHOT_KEY, &row) {
            eprintln!("[usage-limits] failed to keep the limits: {error}");
        }
    }

    fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let Ok(Some(row)) = crate::config::support::load_value::<SnapshotRow>(SNAPSHOT_KEY) else {
            return;
        };
        if row.version != SNAPSHOT_VERSION {
            return;
        }
        self.entries = row
            .providers
            .into_iter()
            .filter(|(id, _)| {
                ProviderId::parse(id).is_some() || matches!(id.as_str(), "grok" | "agy")
            })
            .map(|(id, good)| (id, sanitize(good)))
            .collect();
    }
}

fn sanitize(good: GoodData) -> GoodData {
    let windows = good
        .windows
        .into_iter()
        .take(MAX_PERSISTED_WINDOWS)
        .map(|w| LimitWindow {
            id: truncate(w.id),
            kind: truncate(w.kind),
            label: w.label.map(truncate),
            used_percent: clamp_f64(w.used_percent),
            status: w.status.map(truncate),
            ..w
        })
        .collect();
    GoodData {
        plan: good.plan.map(truncate),
        windows,
        credits: good.credits.map(|c| Credits {
            balance: c.balance.map(truncate),
            ..c
        }),
        using_overage: good.using_overage,
        reset_credits: good.reset_credits.map(|rc| ResetCredits {
            available_count: rc.available_count,
            credits: rc.credits.map(|list| {
                list.into_iter()
                    .take(MAX_PERSISTED_RESET_CREDITS)
                    .map(|credit| ResetCredit {
                        id: truncate(credit.id),
                        reset_type: credit.reset_type.map(truncate),
                        status: credit.status.map(truncate),
                        granted_at: credit.granted_at,
                        expires_at: credit.expires_at,
                        title: credit.title.map(truncate),
                        description: credit.description.map(truncate),
                    })
                    .collect()
            }),
        }),
        fetched_at: good.fetched_at,
    }
}

fn truncate(text: String) -> String {
    if text.chars().count() <= MAX_PERSISTED_TEXT {
        return text;
    }
    text.chars().take(MAX_PERSISTED_TEXT).collect()
}

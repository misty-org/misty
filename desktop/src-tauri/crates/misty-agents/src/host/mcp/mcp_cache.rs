//! Answers that are slow to get and change rarely, kept in memory for a short while. A call goes through every rule
//! before one is looked up, and an answer is kept under the account and the rights it was given to, so nobody gets what
//! they couldn't have asked for. Pages, files, messages, tasks, keys, errors and what a rule said are never kept.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{canonical_input_hash, lock, CallerKind, HostMcpRun, HostMcpServer};
use crate::tools::ActionSpec;

const MINUTE: Duration = Duration::from_secs(60);
const MOST_ROWS: usize = 300;
const MOST_ROW_BYTES: usize = 512 * 1024;
const MOST_BYTES: usize = 16 * 1024 * 1024;

tokio::task_local! {
    /// The one who asks wants it from where it comes from, and not what was kept.
    pub(crate) static FRESH: bool;
}

pub(super) fn wants_fresh() -> bool {
    FRESH.try_with(|fresh| *fresh).unwrap_or(false)
}

/// The lists of Misty's own that are kept, each for a minute. Someone else may change them in between.
const LISTS: [(&str, &str); 8] = [
    ("spaces", "list"),
    ("spaces", "info"),
    ("spaces", "channels_list"),
    ("spaces", "members_list"),
    ("spaces", "roles_list"),
    ("teams", "list"),
    ("teams", "setup_get"),
    ("teams", "project_list"),
];

struct Row {
    /// What it is, in words that say nothing of what is in it.
    what: String,
    domain: &'static str,
    value: Value,
    /// The Space it is about.
    space: String,
    made: Instant,
    life: Duration,
    bytes: usize,
}

#[derive(Default)]
struct Rows {
    account: String,
    kept: HashMap<String, Row>,
    /// Goes up when something is dropped, so an answer asked for before that isn't kept after it.
    turn: u64,
}

#[derive(Default)]
pub(super) struct Cache(Mutex<Rows>);

/// Where an answer that is on its way goes.
pub(super) struct Place {
    key: String,
    turn: u64,
}

pub(super) struct Found {
    pub value: Value,
    pub space: String,
}

impl Cache {
    /// The place of an answer, and what is there already. What another account was given goes first.
    pub(super) fn look(&self, account: &str, key: String, fresh: bool) -> (Place, Option<Found>) {
        let mut rows = lock(&self.0);
        if rows.account != account {
            rows.account = account.to_owned();
            rows.kept.clear();
            rows.turn += 1;
        }
        rows.kept.retain(|_, row| row.made.elapsed() < row.life);
        let found = rows.kept.get(&key).filter(|_| !fresh).map(|row| Found {
            value: row.value.clone(),
            space: row.space.clone(),
        });
        let turn = rows.turn;
        (Place { key, turn }, found)
    }

    pub(super) fn keep(
        &self,
        place: Place,
        (domain, what): (&'static str, String),
        value: &Value,
        space: &str,
        life: Duration,
    ) {
        let bytes = value.to_string().len();
        let mut rows = lock(&self.0);
        if rows.turn != place.turn || bytes > MOST_ROW_BYTES {
            return;
        }
        let row = Row {
            what,
            domain,
            value: value.clone(),
            space: space.to_owned(),
            made: Instant::now(),
            life,
            bytes,
        };
        rows.kept.insert(place.key, row);
        while rows.kept.len() > MOST_ROWS
            || rows.kept.values().map(|row| row.bytes).sum::<usize>() > MOST_BYTES
        {
            let oldest = rows.kept.iter().min_by_key(|(_, row)| row.made);
            let Some(key) = oldest.map(|(key, _)| key.clone()) else {
                break;
            };
            rows.kept.remove(&key);
        }
    }

    fn drop_where(&self, goes: impl Fn(&Row) -> bool) -> usize {
        let mut rows = lock(&self.0);
        let before = rows.kept.len();
        rows.kept.retain(|_, row| !goes(row));
        rows.turn += 1;
        before - rows.kept.len()
    }

    /// Something of this part of Misty was changed, or may have been.
    pub(super) fn changed(&self, domain: &str) {
        // A Space holds its teams.
        self.drop_where(|row| {
            row.domain == domain || (domain == "spaces" && row.domain == "teams")
        });
    }

    fn clear(&self, words: &str) -> usize {
        let words = words.trim().to_lowercase();
        self.drop_where(|row| row.what.to_lowercase().contains(&words))
    }

    fn list(&self) -> Vec<Value> {
        let rows = lock(&self.0);
        let mut kept: Vec<&Row> = rows
            .kept
            .values()
            .filter(|row| row.made.elapsed() < row.life)
            .collect();
        kept.sort_by_key(|row| (row.what.clone(), row.made));
        kept.iter()
            .map(|row| {
                let age = row.made.elapsed();
                json!({
                    "what": row.what,
                    "ageSeconds": age.as_secs(),
                    "secondsLeft": row.life.saturating_sub(age).as_secs(),
                    "bytes": row.bytes,
                })
            })
            .collect()
    }
}

impl HostMcpServer {
    /// Who is signed in on this computer. Empty when nobody is.
    pub(super) fn account(&self) -> String {
        self.control_opt()
            .map(|control| control.account_id())
            .unwrap_or_default()
    }

    /// Where a list of Misty's own is kept for this run. None for everything that isn't.
    pub(super) fn kept_list(
        &self,
        config: &HostMcpRun,
        spec: &ActionSpec,
        input: &Value,
    ) -> Option<(Place, Option<Found>)> {
        if !LISTS.contains(&(spec.domain, spec.action)) || config.caller != CallerKind::OrdinaryChat
        {
            return None;
        }
        let account = self.account();
        if account.is_empty() {
            return None;
        }
        let rights = json!([
            // The server tells the person more than a pass of an agent's.
            config.origin_kind == super::person::ORIGIN,
            config.api_base,
            config.bot_over_it(),
            format!("{:?}", config.mode),
            config.allowed_tools,
            config.card,
        ]);
        let name = spec.full_name();
        let key = format!("{rights} {}", canonical_input_hash(&name, input));
        Some(self.cache.look(&account, key, wants_fresh()))
    }

    pub(super) fn keep_list(&self, place: Place, spec: &ActionSpec, value: &Value, space: &str) {
        let what = (spec.domain, spec.full_name());
        self.cache.keep(place, what, value, space, MINUTE);
    }

    pub(super) fn exec_cache_list(&self) -> Value {
        json!({ "kept": self.cache.list() })
    }

    pub(super) fn exec_cache_clear(&self, words: &str) -> Value {
        json!({ "forgotten": self.cache.clear(words) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(cache: &Cache, account: &str, key: &str, domain: &'static str, value: Value) {
        let (place, _) = cache.look(account, key.to_owned(), false);
        let what = (domain, format!("{domain}.list"));
        cache.keep(place, what, &value, "", MINUTE);
    }

    fn get(cache: &Cache, account: &str, key: &str) -> Option<Value> {
        let (_, found) = cache.look(account, key.to_owned(), false);
        found.map(|found| found.value)
    }

    #[test]
    fn what_is_kept_goes_when_it_may_be_wrong() {
        let cache = Cache::default();
        put(&cache, "ana", "a", "teams", json!(1));
        put(&cache, "ana", "b", "mcp", json!(2));
        assert_eq!(get(&cache, "ana", "a"), Some(json!(1)));
        assert!(cache.look("ana", "a".to_owned(), true).1.is_none());

        // A change to a Space may be one to its teams.
        cache.changed("spaces");
        assert_eq!(get(&cache, "ana", "a"), None);
        assert_eq!(get(&cache, "ana", "b"), Some(json!(2)));

        // Nobody gets what someone else was given, nor does the first one later.
        assert_eq!(get(&cache, "ben", "b"), None);
        assert_eq!(get(&cache, "ana", "b"), None);
    }

    #[test]
    fn an_answer_from_before_a_change_is_not_kept() {
        let cache = Cache::default();
        let (place, _) = cache.look("ana", "a".to_owned(), false);
        cache.changed("teams");
        cache.keep(
            place,
            ("teams", "teams.list".to_owned()),
            &json!(1),
            "",
            MINUTE,
        );
        assert_eq!(get(&cache, "ana", "a"), None);
    }

    #[test]
    fn it_can_be_seen_and_emptied_by_words() {
        let cache = Cache::default();
        put(&cache, "ana", "a", "teams", json!("x"));
        put(&cache, "ana", "b", "spaces", json!("y"));
        assert_eq!(cache.list().len(), 2);
        assert_eq!(cache.clear("Teams"), 1);
        assert_eq!(cache.clear(""), 1);
        assert!(cache.list().is_empty());
    }

    #[test]
    fn only_short_lists_without_anyones_words_are_kept() {
        for (domain, action) in LISTS {
            let spec = crate::tools::lookup(domain, action).unwrap();
            assert!(spec.read_only() && spec.idempotent, "{domain}.{action}");
        }
    }
}

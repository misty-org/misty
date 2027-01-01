//! Permits: what an agent may do, page by page.
//!
//! When a run starts, the server hands over one permit with everything in it: the owner's own rules for each page, and
//! those of each Space the run may work in. It is checked here once and then travels with the run, where its agent can't
//! change it. Nothing is asked again until someone changes the rules.
//!
//! The owner's own rules count only as one of their devices signed them (`misty.permissions.v1`). Looser rules need the
//! key behind the owner's finger or face. Where a signature is missing, too old, or from a device that isn't the
//! owner's anymore, everything asks, so a server someone broke into can never loosen what agents may do here.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::permits::Given;
use crate::tools::{own_permit_payload, Page, RuleValue, Rules};
use misty_core::auth::{verify_signed_record, DOMAIN_PERMISSIONS};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::host::remote::device_trust::DeviceTrust;
use crate::host::remote::realtime::{Failure, Realtime};

/// How long rules count without being read again. The server says so when they change, so this is only for a change
/// this computer never heard of.
const KEPT_FOR: Duration = Duration::from_secs(60 * 60);
/// The same while the live connection is down.
const KEPT_UNHEARD: Duration = Duration::from_secs(10);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SavedPermit {
    pub page: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub rules: Value,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub signed_by_device_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnPermit {
    pub page: Page,
    pub version: String,
    pub rules: Rules,
    #[cfg_attr(not(test), allow(dead_code))]
    pub trusted: bool,
}

/// What one run may do, all at once. It comes with the answer that starts the run.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Permit {
    /// What the run was given, held to what the runs above it have.
    pub given: Given,
    own: HashMap<Page, OwnPermit>,
    spaces: HashMap<String, SpacePermit>,
    /// How many changes of the rules this computer had heard of when it was asked for.
    asked_at: u64,
    read_at: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpacePermit {
    pub name: String,
    pub pages: HashMap<Page, Rules>,
}

impl Permit {
    pub(crate) fn own(&self, page: Page) -> Option<&OwnPermit> {
        self.own.get(&page)
    }

    pub(crate) fn is_newer_than(&self, other: &Self) -> bool {
        (self.asked_at, self.read_at) > (other.asked_at, other.read_at)
    }

    pub(crate) fn space(&self, id: &str) -> Option<&SpacePermit> {
        self.spaces.get(id.trim())
    }
}

/// How the server writes the rules of one Space.
#[derive(Deserialize)]
struct SavedSpace {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    pages: Vec<SavedPermit>,
}

/// The newest of the owner's own rules for a page that counted here. It is sealed on this computer, so neither a server
/// nor a restart brings an older one back.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Baseline {
    revision: i64,
    rules: Value,
}

/// Returns true if `next` permits more than `before` (any rule becomes less strict,
/// any place override becomes less strict or is removed, or the hourly change limit grows).
pub(crate) fn loosens(before: &Rules, next: &Rules) -> bool {
    // RuleValue ordering: Yes < Ask < No (smaller is looser).
    if next.read < before.read || next.share_outside < before.share_outside {
        return true;
    }
    for (group, before_val) in &before.change {
        let next_val = next.change.get(group).copied().unwrap_or(RuleValue::No);
        if next_val < *before_val {
            return true;
        }
    }
    let eff = |limit: u32| if limit == 0 { u32::MAX } else { limit };
    if eff(next.changes_per_hour) > eff(before.changes_per_hour) {
        return true;
    }
    for (place, before_place) in &before.places {
        let next_place = next.places.get(place);
        let (nr, nc, ns) = match next_place {
            Some(p) => (p.read, p.change, p.share_outside),
            None => (RuleValue::Yes, RuleValue::Yes, RuleValue::Yes),
        };
        if nr < before_place.read || nc < before_place.change || ns < before_place.share_outside {
            return true;
        }
    }
    false
}

#[derive(Default)]
pub(crate) struct Permits {
    own: Mutex<Option<(Instant, HashMap<Page, OwnPermit>)>>,
    /// By account and page.
    baselines: Mutex<HashMap<(String, Page), Baseline>>,
    /// Goes up with every change of the rules. A permit asked for before the last one is read again.
    changes: AtomicU64,
}

/// None when the sealed store can't be read. Then nothing says which rules are too old.
fn known_baseline<'a>(
    known: &'a mut HashMap<(String, Page), Baseline>,
    trust: &DeviceTrust,
    page: Page,
) -> Option<&'a Baseline> {
    Some(match known.entry((trust.account(), page)) {
        Entry::Occupied(known) => known.into_mut(),
        Entry::Vacant(new) => {
            let kept = trust.load_permit_baseline(page.as_str()).ok()?;
            new.insert(
                kept.and_then(|raw| serde_json::from_str(&raw).ok())
                    .unwrap_or_default(),
            )
        }
    })
}

fn keep_baseline(
    known: &mut HashMap<(String, Page), Baseline>,
    trust: &DeviceTrust,
    page: Page,
    doc: &SavedPermit,
) {
    let kept = known.entry((trust.account(), page)).or_default();
    if doc.revision <= kept.revision {
        return;
    }
    *kept = Baseline {
        revision: doc.revision,
        rules: doc.rules.clone(),
    };
    if let Err(error) = trust.save_permit_baseline(page.as_str(), &json!(kept).to_string()) {
        tracing::warn!(%error, page = page.as_str(), "a permit couldn't be kept");
    }
}

/// What holds without rules that count: everything asks, and what the owner's last one refused stays refused.
fn ask_first(page: Page, last: Option<&Baseline>) -> Rules {
    let rules = Rules::untrusted(page);
    match last {
        Some(last) if last.revision > 0 => rules.and(&Rules::own_from_json(page, &last.rules)),
        _ => rules,
    }
}

impl Permits {
    pub(crate) fn changes_so_far(&self) -> u64 {
        self.changes.load(Ordering::SeqCst)
    }

    /// Whether a permit still says what its owner wants. Without the live connection nobody tells this computer about a
    /// change or a stop, so it looks sooner.
    pub(crate) fn holds(&self, permit: &Permit, hears: bool) -> bool {
        let kept_for = if hears { KEPT_FOR } else { KEPT_UNHEARD };
        permit.asked_at == self.changes_so_far() && permit.read_at.elapsed() < kept_for
    }

    /// The same permit for a while longer, when the server can't be reached. None when the rules changed since.
    pub(crate) fn kept_longer(&self, permit: &Permit) -> Option<Permit> {
        (permit.asked_at == self.changes_so_far()).then(|| Permit {
            given: permit.given.clone(),
            own: permit.own.clone(),
            spaces: permit.spaces.clone(),
            asked_at: permit.asked_at,
            read_at: Instant::now(),
        })
    }

    /// Checks a permit as it arrives. None for one that can't be read whole.
    pub(crate) fn read(&self, trust: &DeviceTrust, body: &Value, asked_at: u64) -> Option<Permit> {
        let given: Given = serde_json::from_value(body["given"].clone()).ok()?;
        let saved: Vec<SavedPermit> = serde_json::from_value(body["own"].clone()).ok()?;
        let spaces: Vec<SavedSpace> = serde_json::from_value(body["spaces"].clone()).ok()?;
        let mut own: HashMap<Page, OwnPermit> = saved
            .iter()
            .filter_map(|permit| self.verify_own(trust, permit))
            .map(|permit| (permit.page, permit))
            .collect();
        for page in Page::ALL {
            own.entry(page)
                .or_insert_with(|| self.nothing_said(trust, page));
        }
        let spaces = spaces
            .into_iter()
            .map(|space| {
                let pages = space
                    .pages
                    .iter()
                    .filter_map(|saved| {
                        let page = Page::parse(&saved.page).filter(|page| page.is_space())?;
                        Some((page, Rules::from_json(page, &saved.rules)))
                    })
                    .collect();
                let name = space.name;
                (space.id, SpacePermit { name, pages })
            })
            .collect();
        Some(Permit {
            given,
            own,
            spaces,
            asked_at,
            read_at: Instant::now(),
        })
    }

    /// Checks who signed the owner's own rules for a page, with which key, and that they aren't older than the last ones.
    pub(crate) fn verify_own(&self, trust: &DeviceTrust, doc: &SavedPermit) -> Option<OwnPermit> {
        let page = Page::parse(&doc.page)?;
        let mut baselines = lock(&self.baselines);
        let baseline = known_baseline(&mut baselines, trust, page);
        let untrusted = |reason: &str| {
            tracing::warn!(
                page = page.as_str(),
                revision = doc.revision,
                reason,
                "the owner's own rules couldn't be checked, so everything asks"
            );
            Some(OwnPermit {
                page,
                version: doc.version.clone(),
                rules: ask_first(page, baseline),
                trusted: false,
            })
        };
        let Some(baseline) = baseline else {
            return untrusted("the last known rules can't be read");
        };

        if doc.revision < 0 {
            return untrusted("negative revision");
        }
        let parsed = Rules::own_from_json(page, &doc.rules);
        if doc.revision < baseline.revision {
            return untrusted("revision rollback");
        }

        if doc.revision == 0 {
            let defaults = Rules::own_defaults(page);
            if loosens(&defaults, &parsed) {
                return untrusted("unsigned revision 0 loosens defaults");
            }
            return Some(OwnPermit {
                page,
                version: doc.version.clone(),
                rules: parsed,
                trusted: true,
            });
        }

        let device_id = doc.signed_by_device_id.trim();
        let sig = doc.signature.trim();
        if device_id.is_empty() || sig.is_empty() {
            return untrusted("missing signature or device id");
        }
        if trust.is_removed(device_id) {
            return untrusted("signed by revoked device");
        }

        let payload = own_permit_payload(page, doc.revision, &doc.rules);
        let verified_up = trust
            .user_present_key_of(device_id)
            .ok()
            .and_then(|jkt| verify_signed_record(sig, DOMAIN_PERMISSIONS, &payload, &jkt).ok())
            .filter(|v| v.version == doc.revision);

        if verified_up.is_some() {
            keep_baseline(&mut baselines, trust, page, doc);
            return Some(OwnPermit {
                page,
                version: doc.version.clone(),
                rules: parsed,
                trusted: true,
            });
        }

        // Background key is ONLY allowed when the change does NOT loosen permissions.
        let prev_rules = if baseline.revision == 0 {
            Rules::own_defaults(page)
        } else {
            Rules::own_from_json(page, &baseline.rules)
        };
        if loosens(&prev_rules, &parsed) {
            return untrusted("loosening requires user-present key");
        }

        let verified_bg = trust
            .background_key_of(device_id)
            .ok()
            .and_then(|jkt| verify_signed_record(sig, DOMAIN_PERMISSIONS, &payload, &jkt).ok())
            .filter(|v| v.version == doc.revision);

        if verified_bg.is_some() {
            keep_baseline(&mut baselines, trust, page, doc);
            return Some(OwnPermit {
                page,
                version: doc.version.clone(),
                rules: parsed,
                trusted: true,
            });
        }

        untrusted("signature verification failed")
    }

    /// The owner's own rules for a page, for work that carries no permit.
    pub(crate) async fn own(
        &self,
        realtime: &Realtime,
        trust: &DeviceTrust,
        page: Page,
    ) -> OwnPermit {
        if let Some(cached) = {
            let guard = lock(&self.own);
            guard
                .as_ref()
                .filter(|(at, _)| at.elapsed() < KEPT_FOR)
                .and_then(|(_, map)| map.get(&page).cloned())
        } {
            return cached;
        }
        match realtime.get("/me/permission-documents").await {
            Ok(body) => {
                let saved: Vec<SavedPermit> =
                    serde_json::from_value(body["documents"].clone()).unwrap_or_default();
                let mut map = HashMap::new();
                for raw in &saved {
                    if let Some(verified) = self.verify_own(trust, raw) {
                        map.insert(verified.page, verified);
                    }
                }
                let result = map.get(&page).cloned();
                *lock(&self.own) = Some((Instant::now(), map));
                result.unwrap_or_else(|| self.nothing_said(trust, page))
            }
            Err(err) => {
                // Out of reach isn't a change. The rules that were checked here last still count, unless they changed.
                let known = lock(&self.own)
                    .as_ref()
                    .filter(|_| matches!(err, Failure::Server(_)))
                    .and_then(|(_, map)| map.get(&page).cloned());
                if let Some(known) = known {
                    return known;
                }
                tracing::debug!(
                    page = page.as_str(),
                    error = %err,
                    "the owner's own rules couldn't be read, so everything asks"
                );
                self.nothing_said(trust, page)
            }
        }
    }

    fn nothing_said(&self, trust: &DeviceTrust, page: Page) -> OwnPermit {
        let mut baselines = lock(&self.baselines);
        OwnPermit {
            page,
            version: String::new(),
            rules: ask_first(page, known_baseline(&mut baselines, trust, page)),
            trusted: false,
        }
    }

    /// Reads a Space's rules for one page. It is never kept: it is the only thing that says whether a
    /// shared workspace may run an agent or push, so a change counts from the next question on. `Ok(None)` means that
    /// there are none for this person.
    pub(crate) async fn space_rules(
        &self,
        realtime: &Realtime,
        space_id: &str,
        page: Page,
    ) -> Result<Option<Rules>, Failure> {
        let space_id = space_id.trim();
        if space_id.is_empty() || !page.is_space() {
            return Ok(None);
        }
        let encoded: String = url::form_urlencoded::byte_serialize(space_id.as_bytes()).collect();
        let body = match realtime
            .get(&format!("/spaces/{encoded}/permission-documents"))
            .await
        {
            Err(failure) if failure.status() == Some(404) => return Ok(None),
            answer => answer?,
        };
        let permits: Vec<SavedPermit> =
            serde_json::from_value(body["documents"].clone()).unwrap_or_default();
        Ok(permits
            .iter()
            .find(|permit| Page::parse(&permit.page) == Some(page))
            .map(|permit| Rules::from_json(page, &permit.rules)))
    }

    /// Someone changed the owner's own rules for a page, or any of them. Every permit is read again before it is used.
    pub(crate) fn changed(&self, page: Option<&str>) {
        self.changes.fetch_add(1, Ordering::SeqCst);
        let mut own = lock(&self.own);
        match (page.and_then(Page::parse), own.as_mut()) {
            (Some(page), Some((_, permits))) => {
                permits.remove(&page);
            }
            _ => *own = None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use misty_core::auth::ProofKey;

    use super::*;
    use crate::host::remote::realtime::{MemoryVault, Vault};

    fn signed_doc(
        key: &ProofKey,
        device_id: &str,
        page: Page,
        revision: i64,
        rules: Value,
    ) -> SavedPermit {
        let payload = own_permit_payload(page, revision, &rules);
        let sig = key
            .sign_record(DOMAIN_PERMISSIONS, &payload, revision, 1_790_000_000)
            .unwrap();
        SavedPermit {
            page: page.as_str().to_owned(),
            version: format!("0.{revision}.deadbeef"),
            revision,
            rules,
            signature: sig,
            signed_by_device_id: device_id.to_owned(),
        }
    }

    #[test]
    fn a_permit_is_checked_once_and_holds_until_the_rules_change() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault);
        let permits = Permits::default();
        let mut body = json!({
            "given": Given::open(crate::permits::Mode::Full),
            "own": [{ "page": "my_work", "revision": 3, "rules": { "read": "yes" } }],
            "spaces": [{
                "id": "spc_1",
                "name": "Harbor",
                "pages": [{ "page": "tasks", "revision": 1, "rules": { "read": "no" } }],
            }],
        });
        let permit = permits
            .read(&trust, &body, permits.changes_so_far())
            .unwrap();
        // Nobody signed it, so it isn't taken at its word.
        assert!(!permit.own(Page::MyWork).unwrap().trusted);
        let space = permit.space("spc_1").unwrap();
        assert_eq!(space.pages[&Page::Tasks].read, RuleValue::No);
        assert!(permit.space("spc_2").is_none());

        assert!(permits.holds(&permit, true));
        permits.changed(Some("calendar"));
        // One asked for after the change counts before this one, whichever comes in last.
        let next = permits
            .read(&trust, &body, permits.changes_so_far())
            .unwrap();
        assert!(next.is_newer_than(&permit) && !permit.is_newer_than(&next));
        assert!(!permits.holds(&permit, true));
        assert!(permits.kept_longer(&permit).is_none());
        // What a run was given can't be guessed.
        for given in [Value::Null, json!({ "mode": "anything" })] {
            body["given"] = given;
            assert!(permits.read(&trust, &body, 0).is_none());
        }
    }

    #[test]
    fn verifies_signed_owner_docs_and_falls_back_to_untrusted_on_tampering_or_revoked_device() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", Arc::clone(&vault));
        let up = ProofKey::generate().unwrap();
        let bg = ProofKey::generate().unwrap();
        let rogue = ProofKey::generate().unwrap();
        trust
            .pin_self("dev_mac", up.thumbprint(), bg.thumbprint())
            .unwrap();

        let cache = Permits::default();

        // 1. Valid user-present signature loosening `my_work.push` to `yes` succeeds.
        let loosened = json!({
            "read": "yes",
            "change": {
                "start_agents": "yes",
                "edit_files": "yes",
                "commands": "yes",
                "worktrees": "yes",
                "push": "yes"
            },
            "share_outside": "yes",
            "changes_per_hour": 0,
            "notes": "",
            "places": {}
        });
        let doc_v1 = signed_doc(&up, "dev_mac", Page::MyWork, 1, loosened.clone());
        let verified = cache.verify_own(&trust, &doc_v1).unwrap();
        assert!(verified.trusted);
        assert_eq!(verified.rules.value("push", None), RuleValue::Yes);

        // 2. Tampered rules (compromised server edits rules without re-signing) -> Rules::untrusted!
        let mut tampered = doc_v1.clone();
        tampered.rules["change"]["commands"] = json!("no");
        let rejected = cache.verify_own(&trust, &tampered).unwrap();
        assert!(!rejected.trusted);
        assert_eq!(rejected.rules, Rules::untrusted(Page::MyWork));

        // 3. Stricter change signed by background key succeeds!
        let stricter = json!({
            "read": "yes",
            "change": {
                "start_agents": "yes",
                "edit_files": "yes",
                "commands": "ask",
                "worktrees": "yes",
                "push": "no"
            },
            "share_outside": "yes",
            "changes_per_hour": 0,
            "notes": "",
            "places": {}
        });
        let doc_v2 = signed_doc(&bg, "dev_mac", Page::MyWork, 2, stricter);
        let verified_v2 = cache.verify_own(&trust, &doc_v2).unwrap();
        assert!(verified_v2.trusted);
        assert_eq!(verified_v2.rules.value("push", None), RuleValue::No);
        assert_eq!(verified_v2.rules.value("commands", None), RuleValue::Ask);

        // 4. Loosening signed ONLY by background key is rejected -> Rules::untrusted!
        let bg_loosen = signed_doc(&bg, "dev_mac", Page::MyWork, 3, loosened.clone());
        let rejected_bg = cache.verify_own(&trust, &bg_loosen).unwrap();
        assert!(!rejected_bg.trusted);
        // Everything asks, and what the owner's last permit refused stays refused.
        let mut held = Rules::untrusted(Page::MyWork);
        held.change.insert("push".into(), RuleValue::No);
        assert_eq!(rejected_bg.rules, held);

        // 5. Rollback to older revision 1 is rejected -> Rules::untrusted!
        let rollback = cache.verify_own(&trust, &doc_v1).unwrap();
        assert!(!rollback.trusted);
        assert_eq!(rollback.rules, held);

        // 5b. Nor does it count after a restart, and neither does an unsigned permit from before there was one.
        let trust = DeviceTrust::open(dir.path(), "owner_1", Arc::clone(&vault));
        let restarted = Permits::default();
        let mut unsigned = doc_v1.clone();
        unsigned.revision = 0;
        for old in [&doc_v1, &unsigned] {
            let said = restarted.verify_own(&trust, old).unwrap();
            assert!(!said.trusted);
            assert_eq!(said.rules, held);
        }
        assert!(restarted.verify_own(&trust, &doc_v2).unwrap().trusted);
        // Another account on this computer starts with its own.
        let other = DeviceTrust::open(dir.path(), "owner_2", Arc::clone(&vault));
        other
            .pin_self("dev_mac", up.thumbprint(), bg.thumbprint())
            .unwrap();
        assert!(restarted.verify_own(&other, &doc_v1).unwrap().trusted);

        // 6. Unknown signer or revoked device -> Rules::untrusted!
        let rogue_doc = signed_doc(&rogue, "dev_rogue", Page::Settings, 1, json!({}));
        assert!(!cache.verify_own(&trust, &rogue_doc).unwrap().trusted);

        let phone_up = ProofKey::generate().unwrap();
        trust
            .trust_confirmed_device(
                "dev_phone".into(),
                phone_up.thumbprint().into(),
                String::new(),
                "dev_mac".into(),
            )
            .unwrap();
        let phone_doc = signed_doc(&phone_up, "dev_phone", Page::Calendar, 1, json!({}));
        assert!(cache.verify_own(&trust, &phone_doc).unwrap().trusted);
        trust.revoke_device_local("dev_phone").unwrap();
        let revoked_doc = signed_doc(&phone_up, "dev_phone", Page::Calendar, 2, json!({}));
        let res = cache.verify_own(&trust, &revoked_doc).unwrap();
        assert!(!res.trusted);
        assert_eq!(res.rules, Rules::untrusted(Page::Calendar));
    }
}

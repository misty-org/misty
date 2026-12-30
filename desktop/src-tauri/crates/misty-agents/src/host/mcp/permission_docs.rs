//! Permission document cache and local cryptographic signature verification (Phase 2).
//!
//! Fetches Space permission documents (`/spaces/{spaceID}/permission-documents`) and the
//! owner's own permission documents (`/me/permission-documents`). Every owner document with
//! `revision > 0` MUST verify locally under `DOMAIN_PERMISSIONS` (`misty.permissions.v1`)
//! against a confirmed, non-revoked device key in `DeviceTrust`:
//! - Loosening rules requires the device's `user_present_jkt`.
//! - Tightening / equal rules may be signed by `user_present_jkt` or `background_jkt`.
//! - Any missing, tampered, rolled-back, unknown-device, or revoked-device signature falls
//!   back strictly to `Rules::untrusted(page)` so a compromised server can NEVER loosen
//!   what agents may do on this computer (`my_work`, global docs, etc.).

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::tools::{own_document_payload, Page, RuleValue, Rules};
use misty_core::auth::{verify_signed_record, DOMAIN_PERMISSIONS};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::host::remote::device_trust::DeviceTrust;
use crate::host::remote::realtime::{Failure, Realtime};

const CACHE_TTL: Duration = Duration::from_secs(5 * 60);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RawPermissionDocument {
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

#[derive(Debug, Clone)]
pub(crate) struct CachedOwnDoc {
    pub page: Page,
    pub version: String,
    pub rules: Rules,
    #[cfg_attr(not(test), allow(dead_code))]
    pub trusted: bool,
}

/// The newest of the owner's documents for a page that counted here. It is sealed on this computer, so neither a server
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
pub(crate) struct PermissionDocCache {
    own: Mutex<Option<(Instant, HashMap<Page, CachedOwnDoc>)>>,
    /// By account and page.
    baselines: Mutex<HashMap<(String, Page), Baseline>>,
}

/// None when the sealed store can't be read. Then nothing says which documents are too old.
fn known_baseline<'a>(
    known: &'a mut HashMap<(String, Page), Baseline>,
    trust: &DeviceTrust,
    page: Page,
) -> Option<&'a Baseline> {
    Some(match known.entry((trust.account(), page)) {
        Entry::Occupied(known) => known.into_mut(),
        Entry::Vacant(new) => {
            let kept = trust.load_document_baseline(page.as_str()).ok()?;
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
    doc: &RawPermissionDocument,
) {
    let kept = known.entry((trust.account(), page)).or_default();
    if doc.revision <= kept.revision {
        return;
    }
    *kept = Baseline {
        revision: doc.revision,
        rules: doc.rules.clone(),
    };
    if let Err(error) = trust.save_document_baseline(page.as_str(), &json!(kept).to_string()) {
        tracing::warn!(%error, page = page.as_str(), "a permission document couldn't be kept");
    }
}

/// What holds without a document that counts: everything asks, and what the owner's last one refused stays refused.
fn ask_first(page: Page, last: Option<&Baseline>) -> Rules {
    let rules = Rules::untrusted(page);
    match last {
        Some(last) if last.revision > 0 => rules.and(&Rules::own_from_json(page, &last.rules)),
        _ => rules,
    }
}

impl PermissionDocCache {
    /// Verifies one owner permission document against `DeviceTrust`.
    /// Falls back to `Rules::untrusted(page)` whenever signature, device trust,
    /// key tier, or monotonic revision fails.
    pub(crate) fn verify_own_document(
        &self,
        trust: &DeviceTrust,
        doc: &RawPermissionDocument,
    ) -> Option<CachedOwnDoc> {
        let page = Page::parse(&doc.page)?;
        let mut baselines = lock(&self.baselines);
        let baseline = known_baseline(&mut baselines, trust, page);
        let untrusted = |reason: &str| {
            tracing::warn!(
                page = page.as_str(),
                revision = doc.revision,
                reason,
                "owner permission document failed local verification; falling back to untrusted ask-first rules"
            );
            Some(CachedOwnDoc {
                page,
                version: doc.version.clone(),
                rules: ask_first(page, baseline),
                trusted: false,
            })
        };
        let Some(baseline) = baseline else {
            return untrusted("the last known document can't be read");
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
            return Some(CachedOwnDoc {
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

        let payload = own_document_payload(page, doc.revision, &doc.rules);
        let verified_up = trust
            .user_present_key_of(device_id)
            .ok()
            .and_then(|jkt| verify_signed_record(sig, DOMAIN_PERMISSIONS, &payload, &jkt).ok())
            .filter(|v| v.version == doc.revision);

        if verified_up.is_some() {
            keep_baseline(&mut baselines, trust, page, doc);
            return Some(CachedOwnDoc {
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
            return Some(CachedOwnDoc {
                page,
                version: doc.version.clone(),
                rules: parsed,
                trusted: true,
            });
        }

        untrusted("signature verification failed")
    }

    /// Returns the locally verified owner permission document for `page`, fetching and
    /// caching `/me/permission-documents` when needed. Fails closed to `Rules::untrusted`.
    pub(crate) async fn own_doc(
        &self,
        realtime: &Realtime,
        trust: &DeviceTrust,
        page: Page,
    ) -> CachedOwnDoc {
        if let Some(cached) = {
            let guard = lock(&self.own);
            guard
                .as_ref()
                .filter(|(at, _)| at.elapsed() < CACHE_TTL)
                .and_then(|(_, map)| map.get(&page).cloned())
        } {
            return cached;
        }
        match realtime.get("/me/permission-documents").await {
            Ok(body) => {
                let raw_docs: Vec<RawPermissionDocument> =
                    serde_json::from_value(body["documents"].clone()).unwrap_or_default();
                let mut map = HashMap::new();
                for raw in &raw_docs {
                    if let Some(verified) = self.verify_own_document(trust, raw) {
                        map.insert(verified.page, verified);
                    }
                }
                let result = map.get(&page).cloned();
                *lock(&self.own) = Some((Instant::now(), map));
                result.unwrap_or_else(|| self.nothing_said(trust, page))
            }
            Err(err) => {
                tracing::debug!(
                    page = page.as_str(),
                    error = %err,
                    "could not fetch owner permission documents; using untrusted ask-first fallback"
                );
                self.nothing_said(trust, page)
            }
        }
    }

    fn nothing_said(&self, trust: &DeviceTrust, page: Page) -> CachedOwnDoc {
        let mut baselines = lock(&self.baselines);
        CachedOwnDoc {
            page,
            version: String::new(),
            rules: ask_first(page, known_baseline(&mut baselines, trust, page)),
            trusted: false,
        }
    }

    /// Reads a Space's permission document for one page. It is never kept: it is the only thing that says whether a
    /// shared workspace may run an agent or push, so a change counts from the next question on. `Ok(None)` means that
    /// there is no such document for this person.
    pub(crate) async fn space_doc(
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
        let documents: Vec<RawPermissionDocument> =
            serde_json::from_value(body["documents"].clone()).unwrap_or_default();
        Ok(documents
            .iter()
            .find(|document| Page::parse(&document.page) == Some(page))
            .map(|document| Rules::from_json(page, &document.rules)))
    }

    /// Forgets the owner's document for a page, or all of them, so that the next question reads it again.
    pub(crate) fn invalidate_own(&self, page: Option<&str>) {
        let mut own = lock(&self.own);
        match (page.and_then(Page::parse), own.as_mut()) {
            (Some(page), Some((_, documents))) => {
                documents.remove(&page);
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
    ) -> RawPermissionDocument {
        let payload = own_document_payload(page, revision, &rules);
        let sig = key
            .sign_record(DOMAIN_PERMISSIONS, &payload, revision, 1_790_000_000)
            .unwrap();
        RawPermissionDocument {
            page: page.as_str().to_owned(),
            version: format!("0.{revision}.deadbeef"),
            revision,
            rules,
            signature: sig,
            signed_by_device_id: device_id.to_owned(),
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

        let cache = PermissionDocCache::default();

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
        let verified = cache.verify_own_document(&trust, &doc_v1).unwrap();
        assert!(verified.trusted);
        assert_eq!(verified.rules.value("push", None), RuleValue::Yes);

        // 2. Tampered rules (compromised server edits rules without re-signing) -> Rules::untrusted!
        let mut tampered = doc_v1.clone();
        tampered.rules["change"]["commands"] = json!("no");
        let rejected = cache.verify_own_document(&trust, &tampered).unwrap();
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
        let verified_v2 = cache.verify_own_document(&trust, &doc_v2).unwrap();
        assert!(verified_v2.trusted);
        assert_eq!(verified_v2.rules.value("push", None), RuleValue::No);
        assert_eq!(verified_v2.rules.value("commands", None), RuleValue::Ask);

        // 4. Loosening signed ONLY by background key is rejected -> Rules::untrusted!
        let bg_loosen = signed_doc(&bg, "dev_mac", Page::MyWork, 3, loosened.clone());
        let rejected_bg = cache.verify_own_document(&trust, &bg_loosen).unwrap();
        assert!(!rejected_bg.trusted);
        // Everything asks, and what the owner's last document refused stays refused.
        let mut held = Rules::untrusted(Page::MyWork);
        held.change.insert("push".into(), RuleValue::No);
        assert_eq!(rejected_bg.rules, held);

        // 5. Rollback to older revision 1 is rejected -> Rules::untrusted!
        let rollback = cache.verify_own_document(&trust, &doc_v1).unwrap();
        assert!(!rollback.trusted);
        assert_eq!(rollback.rules, held);

        // 5b. Nor does it count after a restart, and neither does an unsigned document from before there was one.
        let trust = DeviceTrust::open(dir.path(), "owner_1", Arc::clone(&vault));
        let restarted = PermissionDocCache::default();
        let mut unsigned = doc_v1.clone();
        unsigned.revision = 0;
        for old in [&doc_v1, &unsigned] {
            let said = restarted.verify_own_document(&trust, old).unwrap();
            assert!(!said.trusted);
            assert_eq!(said.rules, held);
        }
        assert!(
            restarted
                .verify_own_document(&trust, &doc_v2)
                .unwrap()
                .trusted
        );
        // Another account on this computer starts with its own.
        let other = DeviceTrust::open(dir.path(), "owner_2", Arc::clone(&vault));
        other
            .pin_self("dev_mac", up.thumbprint(), bg.thumbprint())
            .unwrap();
        assert!(
            restarted
                .verify_own_document(&other, &doc_v1)
                .unwrap()
                .trusted
        );

        // 6. Unknown signer or revoked device -> Rules::untrusted!
        let rogue_doc = signed_doc(&rogue, "dev_rogue", Page::Settings, 1, json!({}));
        assert!(
            !cache
                .verify_own_document(&trust, &rogue_doc)
                .unwrap()
                .trusted
        );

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
        assert!(
            cache
                .verify_own_document(&trust, &phone_doc)
                .unwrap()
                .trusted
        );
        trust.revoke_device_local("dev_phone").unwrap();
        let revoked_doc = signed_doc(&phone_up, "dev_phone", Page::Calendar, 2, json!({}));
        let res = cache.verify_own_document(&trust, &revoked_doc).unwrap();
        assert!(!res.trusted);
        assert_eq!(res.rules, Rules::untrusted(Page::Calendar));
    }
}

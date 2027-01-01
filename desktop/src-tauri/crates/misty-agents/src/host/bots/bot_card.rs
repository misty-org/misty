//! Signed Bot Card verification and monotonic version watermark enforcement (Milestone 4).
//!
//! Every Bot job MUST pass `BotCardVerifier::verify_before_run` before executing:
//! 1. Valid `DOMAIN_BOT_CARD` signature from a confirmed trusted device. Anything that adds to the Bot's power
//!    needs its `user_present_jkt`; the background key is enough for the rest (`bot_powers`).
//! 2. `card_version >= local_bot_card_watermarks[account, bot_id]` (rejects server
//!    rollback or tampered copies; updates watermark atomically on valid newer card).
//! 3. Is no older than the card the trigger was made with. A Bot whose card moved on runs with its newest one.
//! 4. Bot is not disabled, archived, or awaiting reconfirmation, and local
//!    `stop_all_bots` halt is not active.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::host::kept_db::KeptDb;
use crate::tools::{BotCardScope, PermissionMode};
use misty_core::auth::{verify_signed_record, DOMAIN_BOT_CARD};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::host::bots::bot_powers::{raises_powers, wants_own_computer};
use crate::host::remote::device_trust::DeviceTrust;
use crate::host::runs::run_family::NO_SPACE;

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotSiteConfig {
    pub origin: String,
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_site_mode")]
    pub mode: String,
    #[serde(default)]
    pub click_allowed: bool,
}

fn default_site_mode() -> String {
    "my_sites".to_owned()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotCardSpec {
    #[serde(default)]
    pub job: String,
    /// How the Bot talks, in its owner's words.
    #[serde(default)]
    pub manner: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub usual_space_id: Option<String>,
    /// `*` is every Space its owner is in. Cards signed before there was a word for that have an empty list instead. A
    /// card that lost its list reaches none.
    #[serde(default = "no_space")]
    pub allowed_spaces: Vec<String>,
    #[serde(default)]
    pub allowed_projects: Vec<String>,
    #[serde(default)]
    pub sites: Vec<BotSiteConfig>,
    #[serde(default)]
    pub open_web_enabled: bool,
    #[serde(default)]
    pub open_web_search_engine: Option<String>,
    #[serde(default)]
    pub command_line_enabled: bool,
    #[serde(default)]
    pub allowed_network_hosts: Vec<String>,
    #[serde(default)]
    pub approved_actions: Vec<String>,
    #[serde(default = "default_mode")]
    pub permission_mode: String,
    #[serde(default = "default_minutes")]
    pub daily_minutes_limit: i64,
    #[serde(default = "default_usd_cents")]
    pub daily_usd_limit_cents: i64,
    #[serde(default)]
    pub default_device_id: Option<String>,
    #[serde(default)]
    pub automations_summary: Vec<String>,
    /// MCP service identifiers explicitly authorized for this Bot on its signed card.
    /// Left out when empty so cards signed without MCP services keep identical canonical bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_mcp_servers: Vec<String>,
}

const EVERY_SPACE: &str = "*";

fn no_space() -> Vec<String> {
    vec![NO_SPACE.to_owned()]
}

impl BotCardSpec {
    /// The Spaces as the rest of the host lists them, where an empty list is every one.
    pub(crate) fn spaces(&self) -> Vec<String> {
        if self.allowed_spaces.iter().any(|id| id == EVERY_SPACE) {
            return Vec::new();
        }
        self.allowed_spaces.clone()
    }
}

fn default_mode() -> String {
    "ask".to_owned()
}

fn default_minutes() -> i64 {
    120
}

fn default_usd_cents() -> i64 {
    500
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedBotRecord {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub default_device_id: Option<String>,
    #[serde(default)]
    pub usual_space_id: Option<String>,
    #[serde(default = "default_mode")]
    pub permission_mode: String,
    #[serde(default = "default_minutes")]
    pub daily_minutes_limit: i64,
    #[serde(default = "default_usd_limit")]
    pub daily_usd_limit_cents: i64,
    pub card_version: i64,
    #[serde(alias = "card_json")]
    pub card: Value,
    pub card_signature: String,
    pub signed_by_device_id: String,
    #[serde(default)]
    pub requires_reconfirm: bool,
    #[serde(default)]
    pub disabled_at: Option<String>,
    #[serde(default)]
    pub archived_at: Option<String>,
}

fn default_usd_limit() -> i64 {
    500
}

/// One earlier card, as the server keeps them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardVersion {
    pub card_version: i64,
    #[serde(alias = "card_json")]
    pub card: Value,
    #[serde(default)]
    pub card_signature: String,
    #[serde(default)]
    pub signed_by_device_id: String,
}

#[derive(Debug, Clone)]
pub struct VerifiedBotCard {
    pub bot_id: String,
    pub name: String,
    pub thread_id: String,
    pub default_device_id: Option<String>,
    pub card_version: i64,
    pub provider: String,
    pub model: Option<String>,
    pub instructions: Option<String>,
    pub permission_mode: PermissionMode,
    pub scope: BotCardScope,
    pub spec: BotCardSpec,
    pub daily_minutes_limit: i64,
    pub daily_usd_limit_cents: i64,
    pub signer_jkt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VerifiedCardBaseline {
    card_version: i64,
    spec: BotCardSpec,
    card: Value,
}

fn effective_card_fields(
    record: &SignedBotRecord,
    spec: &BotCardSpec,
) -> (String, Option<String>, Option<String>, PermissionMode) {
    let provider = if !spec.provider.trim().is_empty() {
        spec.provider.trim().to_ascii_lowercase()
    } else {
        record.provider.trim().to_ascii_lowercase()
    };
    let model = (!spec.model.trim().is_empty())
        .then(|| spec.model.trim().to_owned())
        .or_else(|| (!record.model.trim().is_empty()).then(|| record.model.trim().to_owned()));
    let permission_mode = parse_permission_mode(if !spec.permission_mode.trim().is_empty() {
        &spec.permission_mode
    } else {
        &record.permission_mode
    });
    (provider, model, instructions_of(spec), permission_mode)
}

/// What the Bot is told it is for and how it talks. Only from the signed card: the copy beside it isn't signed.
fn instructions_of(spec: &BotCardSpec) -> Option<String> {
    let parts: Vec<&str> = [spec.job.trim(), spec.manner.trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n\nHow you talk: "))
}

impl VerifiedBotCard {
    /// A Bot that reads the open web starts without the owner's memory, so that nothing private is near a search. It
    /// can still look something up, and then asks before it searches.
    pub fn is_open_web_research(&self) -> bool {
        self.spec.open_web_enabled && self.spec.sites.iter().all(|s| s.mode == "open_web")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardError {
    BotsHalted,
    Disabled(String),
    RequiresReconfirm(String),
    TriggerVersionMismatch {
        trigger: i64,
        card: i64,
    },
    VersionRollback {
        card: i64,
        watermark: i64,
    },
    InvalidSignature(String),
    /// The card adds to the Bot's power, compared with the last one this computer saw, and wasn't signed with the key
    /// that needs its owner.
    NeedsUserPresent(i64),
    InvalidCard(String),
    Storage(String),
}

impl std::fmt::Display for CardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BotsHalted => write!(
                f,
                "All Bots were stopped. Confirm this Bot again before it works."
            ),
            Self::Disabled(id) => write!(f, "Bot '{id}' is disabled or archived."),
            Self::RequiresReconfirm(id) => write!(
                f,
                "Bot '{id}' needs your confirmation before it can run again."
            ),
            Self::TriggerVersionMismatch { trigger, card } => write!(
                f,
                "Job was queued for Bot card version {trigger}, but this computer only has the older version {card}."
            ),
            Self::VersionRollback { card, watermark } => write!(
                f,
                "Refused older Bot card version {card} (this computer already saw version {watermark})."
            ),
            Self::InvalidSignature(why) => write!(f, "Bot card signature invalid: {why}"),
            Self::NeedsUserPresent(version) => write!(
                f,
                "Version {version} of this Bot's card gives it more power and wasn't confirmed by its owner."
            ),
            Self::InvalidCard(why) => write!(f, "Bot card cannot be read: {why}"),
            Self::Storage(why) => write!(f, "Could not check Bot card watermark: {why}"),
        }
    }
}

impl std::error::Error for CardError {}

/// Produces deterministic sorted-key canonical bytes for `DOMAIN_BOT_CARD` signatures.
pub fn canonical_card_payload(bot_id: &str, card_version: i64, card_json: &Value) -> Vec<u8> {
    let envelope = json!({
        "bot_id": bot_id,
        "card": canonicalize_value(card_json),
        "card_version": card_version,
    });
    envelope.to_string().into_bytes()
}

pub(crate) fn canonicalize_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, Value> = map
                .iter()
                .map(|(k, v)| (k, canonicalize_value(v)))
                .collect();
            let mut out = serde_json::Map::new();
            for (k, v) in sorted {
                out.insert(k.clone(), v);
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_value).collect()),
        other => other.clone(),
    }
}

pub fn parse_permission_mode(raw: &str) -> PermissionMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "bypass" | "full_access" | "full-access" => PermissionMode::Bypass,
        "approved_ahead" | "approved-ahead" | "accept_edits" | "accept-edits" => {
            PermissionMode::ApprovedAhead
        }
        _ => PermissionMode::Ask,
    }
}

pub(crate) struct BotCardVerifier {
    store: KeptDb,
    trust: Arc<DeviceTrust>,
}

impl BotCardVerifier {
    pub(crate) fn new(dir: &Path, _account: &str, trust: Arc<DeviceTrust>) -> Arc<Self> {
        Arc::new(Self {
            store: KeptDb::at(dir.join("misty.db")),
            trust,
        })
    }

    pub(crate) fn watermark(&self, bot_id: &str) -> Result<Option<i64>, CardError> {
        let acct = self.trust.account();
        let conn = self
            .store
            .connect()
            .map_err(|e| CardError::Storage(e.to_string()))?;
        conn.query_row(
            "SELECT max_card_version FROM local_bot_card_watermarks WHERE account = ?1 AND bot_id = ?2",
            params![acct, bot_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| CardError::Storage(e.to_string()))
    }

    fn bump_watermark(&self, bot_id: &str, version: i64) -> Result<(), CardError> {
        let acct = self.trust.account();
        let conn = self
            .store
            .connect()
            .map_err(|e| CardError::Storage(e.to_string()))?;
        conn.execute(
            "INSERT INTO local_bot_card_watermarks (account, bot_id, max_card_version, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, bot_id)
             DO UPDATE SET max_card_version = MAX(max_card_version, excluded.max_card_version),
                           updated_at = excluded.updated_at",
            params![acct, bot_id, version, now_secs()],
        )
        .map_err(|e| CardError::Storage(e.to_string()))?;
        Ok(())
    }

    fn load_baseline(&self, bot_id: &str) -> Option<VerifiedCardBaseline> {
        self.trust
            .load_verified_card_baseline(bot_id)
            .and_then(|raw| serde_json::from_str::<VerifiedCardBaseline>(&raw).ok())
    }

    fn save_baseline(
        &self,
        bot_id: &str,
        baseline: &VerifiedCardBaseline,
    ) -> Result<(), CardError> {
        let raw = serde_json::to_string(baseline).map_err(|e| CardError::Storage(e.to_string()))?;
        self.trust
            .save_verified_card_baseline(bot_id, &raw)
            .map_err(|e| CardError::Storage(e.to_string()))
    }

    /// Checks the card a Bot runs with. When it was signed with a background key after changes this computer never saw,
    /// `versions` are the cards in between, and each is checked against the one before it.
    pub(crate) fn verify_with_history(
        &self,
        record: &SignedBotRecord,
        trigger_card_version: Option<i64>,
        versions: &[CardVersion],
    ) -> Result<VerifiedBotCard, CardError> {
        let seen = self.watermark(&record.id)?.unwrap_or(0);
        let mut between: Vec<&CardVersion> = versions
            .iter()
            .filter(|old| old.card_version > seen && old.card_version < record.card_version)
            .collect();
        between.sort_by_key(|old| old.card_version);
        for old in between {
            let step = SignedBotRecord {
                card_version: old.card_version,
                card: old.card.clone(),
                card_signature: old.card_signature.clone(),
                signed_by_device_id: old.signed_by_device_id.clone(),
                ..record.clone()
            };
            // A version whose device is gone, or that was never confirmed, teaches nothing. What comes after it then
            // has to hold up against the last one that did.
            let _ = self.verify_before_run(&step, None);
        }
        self.verify_before_run(record, trigger_card_version)
    }

    /// Whether this computer hasn't run the Bot with this card yet.
    pub(crate) fn is_new(&self, bot_id: &str, card_version: i64) -> bool {
        self.watermark(bot_id)
            .is_ok_and(|seen| seen.is_none_or(|seen| card_version > seen))
    }

    /// Verifies EVERY Bot job BEFORE execution.
    pub(crate) fn verify_before_run(
        &self,
        record: &SignedBotRecord,
        trigger_card_version: Option<i64>,
    ) -> Result<VerifiedBotCard, CardError> {
        if record.disabled_at.as_deref().is_some_and(|s| !s.is_empty())
            || record.archived_at.as_deref().is_some_and(|s| !s.is_empty())
        {
            return Err(CardError::Disabled(record.id.clone()));
        }
        if record.requires_reconfirm {
            return Err(CardError::RequiresReconfirm(record.id.clone()));
        }
        if record.card_version < 1 {
            return Err(CardError::InvalidCard("card_version must be >= 1".into()));
        }
        if let Some(expected) = trigger_card_version.filter(|v| *v > 0) {
            if record.card_version < expected {
                return Err(CardError::TriggerVersionMismatch {
                    trigger: expected,
                    card: record.card_version,
                });
            }
        }
        let seen = self.watermark(&record.id)?;
        // After Stop all Bots, only a card its owner signed since then lets the Bot work again.
        let halted = self.trust.bot_halted(&record.id);
        if halted && record.card_version <= seen.unwrap_or(0) {
            return Err(CardError::BotsHalted);
        }
        if let Some(seen) = seen {
            if record.card_version < seen {
                return Err(CardError::VersionRollback {
                    card: record.card_version,
                    watermark: seen,
                });
            }
        }

        let spec: BotCardSpec = serde_json::from_value(record.card.clone())
            .map_err(|e| CardError::InvalidCard(e.to_string()))?;
        // Signed for a virtual machine, which Misty no longer has. Its owner never agreed to those commands running on
        // this computer, so they confirm the Bot again first.
        if wants_own_computer(&record.card) {
            return Err(CardError::RequiresReconfirm(record.id.clone()));
        }
        let payload = canonical_card_payload(&record.id, record.card_version, &record.card);

        let baseline = self.load_baseline(&record.id);
        let before = baseline.as_ref().map(|old| (&old.spec, &old.card));
        let raises = raises_powers(before, &spec, &record.card);
        let check = |jkt: &str| {
            verify_signed_record(&record.card_signature, DOMAIN_BOT_CARD, &payload, jkt)
        };
        let up_jkt = self
            .trust
            .user_present_key_of(&record.signed_by_device_id)
            .map_err(|err| CardError::InvalidSignature(err.to_string()))?;
        let verified = match check(&up_jkt) {
            Ok(verified) => verified,
            Err(_) if raises || halted => {
                return Err(CardError::NeedsUserPresent(record.card_version));
            }
            Err(_) => {
                let bg_jkt = self
                    .trust
                    .background_key_of(&record.signed_by_device_id)
                    .map_err(|err| CardError::InvalidSignature(err.to_string()))?;
                check(&bg_jkt).map_err(|_| {
                    CardError::InvalidSignature(
                        "card signature failed verification against signer's keys".into(),
                    )
                })?
            }
        };
        if verified.version != record.card_version {
            return Err(CardError::InvalidSignature(format!(
                "signature version {} does not match card_version {}",
                verified.version, record.card_version
            )));
        }

        let (provider, model, instructions, permission_mode) = effective_card_fields(record, &spec);
        let daily_minutes_limit = spec.daily_minutes_limit.max(1);
        let daily_usd_limit_cents = spec.daily_usd_limit_cents.max(0);
        let baseline = VerifiedCardBaseline {
            card_version: record.card_version,
            spec: spec.clone(),
            card: record.card.clone(),
        };
        self.bump_watermark(&record.id, record.card_version)?;
        self.save_baseline(&record.id, &baseline)?;
        if halted {
            self.trust
                .confirm_again(&record.id)
                .map_err(|e| CardError::Storage(e.to_string()))?;
        }

        let scope = scope_from_spec(&spec);
        let default_device_id = spec
            .default_device_id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                record
                    .default_device_id
                    .clone()
                    .filter(|s| !s.trim().is_empty())
            });

        Ok(VerifiedBotCard {
            bot_id: record.id.clone(),
            name: record.name.clone(),
            thread_id: record.thread_id.clone(),
            default_device_id,
            card_version: record.card_version,
            provider,
            model,
            instructions,
            permission_mode,
            scope,
            daily_minutes_limit,
            daily_usd_limit_cents,
            spec,
            signer_jkt: verified.jkt,
        })
    }
}

/// What the gate checks a call against.
pub fn scope_from_spec(spec: &BotCardSpec) -> BotCardScope {
    let allowed_sites: Vec<String> = spec.sites.iter().map(|s| s.origin.clone()).collect();
    let click_allowed_sites: Vec<String> = spec
        .sites
        .iter()
        .filter(|s| s.click_allowed)
        .map(|s| s.origin.clone())
        .collect();
    let has_signed_in_sites = spec.sites.iter().any(|s| s.mode == "my_sites");
    let can_modify_spaces = spec.approved_actions.iter().any(|action| {
        action.starts_with("spaces.")
            || action.starts_with("teams.")
            || action.starts_with("library.")
            || action == "spaces"
            || action == "teams"
            || action == "library"
    });
    BotCardScope {
        allowed_spaces: spec.spaces(),
        allowed_sites,
        allowed_projects: spec.allowed_projects.clone(),
        allowed_network_hosts: spec.allowed_network_hosts.clone(),
        approved_actions: spec.approved_actions.clone(),
        open_web_enabled: spec.open_web_enabled,
        click_allowed_sites,
        has_command_line: spec.command_line_enabled,
        has_signed_in_sites,
        can_modify_spaces,
        allowed_mcp_servers: spec.allowed_mcp_servers.clone(),
        helper_of: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::remote::realtime::{MemoryVault, Vault};
    use misty_core::auth::ProofKey;

    fn signed_record(
        key: &ProofKey,
        device_id: &str,
        bot_id: &str,
        version: i64,
        mode: &str,
    ) -> SignedBotRecord {
        let card = json!({
            "job": "Summarize daily tasks",
            "provider": "claude",
            "model": "sonnet",
            "allowed_spaces": ["sp_1"],
            "allowed_projects": ["proj_1"],
            "sites": [],
            "open_web_enabled": false,
            "command_line_enabled": false,
            "allowed_network_hosts": [],
            "approved_actions": ["teams.task_create"],
            "permission_mode": mode,
            "daily_minutes_limit": 90,
            "daily_usd_limit_cents": 400,
        });
        let payload = canonical_card_payload(bot_id, version, &card);
        let sig = key
            .sign_record(DOMAIN_BOT_CARD, &payload, version, 1_790_000_000)
            .unwrap();
        SignedBotRecord {
            id: bot_id.into(),
            name: "Planner".into(),
            thread_id: "thr_1".into(),
            provider: "claude".into(),
            model: "sonnet".into(),
            instructions: "Help plan".into(),
            default_device_id: Some(device_id.into()),
            usual_space_id: Some("sp_1".into()),
            permission_mode: mode.into(),
            daily_minutes_limit: 90,
            daily_usd_limit_cents: 400,
            card_version: version,
            card,
            card_signature: sig,
            signed_by_device_id: device_id.into(),
            requires_reconfirm: false,
            disabled_at: None,
            archived_at: None,
        }
    }

    #[test]
    fn verifies_user_present_signed_card_rejects_background_key_and_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault);
        let up = ProofKey::generate().unwrap();
        let bg = ProofKey::generate().unwrap();
        trust
            .pin_self("dev_mac", up.thumbprint(), bg.thumbprint())
            .unwrap();
        let verifier = BotCardVerifier::new(dir.path(), "owner_1", trust.clone());

        // A new Bot with more than the starting card needs its owner's key.
        let bg_signed = signed_record(&bg, "dev_mac", "bot_1", 2, "ask");
        assert_eq!(
            verifier.verify_before_run(&bg_signed, Some(2)).unwrap_err(),
            CardError::NeedsUserPresent(2)
        );

        // User-present key succeeds and advances watermark to 2.
        let v2 = signed_record(&up, "dev_mac", "bot_1", 2, "approved_ahead");
        let verified = verifier.verify_before_run(&v2, Some(2)).unwrap();
        assert_eq!(verified.card_version, 2);
        assert_eq!(verified.permission_mode, PermissionMode::ApprovedAhead);
        assert_eq!(verifier.watermark("bot_1").unwrap(), Some(2));

        // A message sent with an older card runs with the newest one. The other way round is refused.
        assert!(verifier.verify_before_run(&v2, Some(1)).is_ok());
        assert!(matches!(
            verifier.verify_before_run(&v2, Some(3)),
            Err(CardError::TriggerVersionMismatch {
                trigger: 3,
                card: 2
            })
        ));

        // Rollback to v1 is rejected even with valid signature!
        let v1 = signed_record(&up, "dev_mac", "bot_1", 1, "bypass");
        assert!(matches!(
            verifier.verify_before_run(&v1, Some(1)),
            Err(CardError::VersionRollback {
                card: 1,
                watermark: 2
            })
        ));

        // Disabled or reconfirm-required Bot is rejected.
        let mut disabled = v2.clone();
        disabled.disabled_at = Some("2026-12-23T00:00:00Z".into());
        assert!(matches!(
            verifier.verify_before_run(&disabled, Some(2)),
            Err(CardError::Disabled(_))
        ));
        let mut reconfirm = v2.clone();
        reconfirm.requires_reconfirm = true;
        assert!(matches!(
            verifier.verify_before_run(&reconfirm, Some(2)),
            Err(CardError::RequiresReconfirm(_))
        ));

        // Stop all Bots halts execution immediately.
        trust.bump_stop_all_bots_epoch().unwrap();
        assert!(matches!(
            verifier.verify_before_run(&v2, Some(2)),
            Err(CardError::BotsHalted)
        ));
    }

    #[test]
    fn a_stopped_bot_works_again_once_its_owner_signs_a_newer_card_and_the_others_dont() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", Arc::clone(&vault));
        let (up, bg) = (ProofKey::generate().unwrap(), ProofKey::generate().unwrap());
        trust
            .pin_self("dev_mac", up.thumbprint(), bg.thumbprint())
            .unwrap();
        let verifier = BotCardVerifier::new(dir.path(), "owner_1", trust.clone());
        let card = |key: &ProofKey, bot: &str, version: i64| {
            signed_record(key, "dev_mac", bot, version, "ask")
        };
        for bot in ["bot_1", "bot_2"] {
            verifier
                .verify_before_run(&card(&up, bot, 1), None)
                .unwrap();
        }
        trust.bump_stop_all_bots_epoch().unwrap();

        // The card from before the stop doesn't count, and neither does a newer one that a program signed.
        assert!(matches!(
            verifier.verify_before_run(&card(&up, "bot_1", 1), None),
            Err(CardError::BotsHalted)
        ));
        assert!(matches!(
            verifier.verify_before_run(&card(&bg, "bot_1", 2), None),
            Err(CardError::NeedsUserPresent(2))
        ));
        assert!(trust.bot_halted("bot_1"));

        verifier
            .verify_before_run(&card(&up, "bot_1", 2), None)
            .unwrap();
        assert!(!trust.bot_halted("bot_1") && trust.bot_halted("bot_2"));
        // It keeps working, also after a restart, and the other one keeps waiting.
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault);
        let verifier = BotCardVerifier::new(dir.path(), "owner_1", trust.clone());
        assert!(verifier
            .verify_before_run(&card(&up, "bot_1", 2), None)
            .is_ok());
        assert!(matches!(
            verifier.verify_before_run(&card(&up, "bot_2", 1), None),
            Err(CardError::BotsHalted)
        ));

        // The next stop holds it again.
        trust.bump_stop_all_bots_epoch().unwrap();
        assert!(trust.bot_halted("bot_1"));
    }

    #[test]
    fn background_key_allowed_only_for_non_elevating_downgrade_not_elevation() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault);
        let up = ProofKey::generate().unwrap();
        let bg = ProofKey::generate().unwrap();
        trust
            .pin_self("dev_mac", up.thumbprint(), bg.thumbprint())
            .unwrap();
        let verifier = BotCardVerifier::new(dir.path(), "owner_1", trust);

        // 1. Initial card at v2 signed with user-present key establishes baseline.
        let v2 = signed_record(&up, "dev_mac", "bot_1", 2, "approved_ahead");
        assert!(verifier.verify_before_run(&v2, Some(2)).is_ok());

        // 2. Non-elevating downgrade to v3 ("approved_ahead" -> "ask") signed with background key succeeds!
        let v3_downgrade = signed_record(&bg, "dev_mac", "bot_1", 3, "ask");
        let verified_v3 = verifier.verify_before_run(&v3_downgrade, Some(3)).unwrap();
        assert_eq!(verified_v3.permission_mode, PermissionMode::Ask);
        assert_eq!(verified_v3.signer_jkt, bg.thumbprint());

        // 3. Re-elevating back to "approved_ahead" at v4 with background key MUST be refused!
        let v4_bg_elevate = signed_record(&bg, "dev_mac", "bot_1", 4, "approved_ahead");
        assert!(matches!(
            verifier.verify_before_run(&v4_bg_elevate, Some(4)),
            Err(CardError::NeedsUserPresent(4))
        ));

        // 4. Raising daily limit at v4 with background key MUST be refused!
        let mut v4_limit_card = v3_downgrade.card.clone();
        v4_limit_card["daily_minutes_limit"] = json!(180);
        let v4_limit_payload = canonical_card_payload("bot_1", 4, &v4_limit_card);
        let v4_limit_sig = bg
            .sign_record(DOMAIN_BOT_CARD, &v4_limit_payload, 4, 1_790_000_000)
            .unwrap();
        let mut v4_limit = v3_downgrade.clone();
        v4_limit.card_version = 4;
        v4_limit.daily_minutes_limit = 180;
        v4_limit.card = v4_limit_card;
        v4_limit.card_signature = v4_limit_sig;
        assert!(matches!(
            verifier.verify_before_run(&v4_limit, Some(4)),
            Err(CardError::NeedsUserPresent(4))
        ));

        // 5. Taking the last team off a card opens every team of its Space, so it MUST be refused too!
        let with_reach = |key: &ProofKey, version: i64, reach: Value| {
            let mut card = v3_downgrade.card.clone();
            card["allowed_projects"] = reach;
            let payload = canonical_card_payload("bot_1", version, &card);
            let mut record = v3_downgrade.clone();
            record.card_version = version;
            record.card = card;
            record.card_signature = key
                .sign_record(DOMAIN_BOT_CARD, &payload, version, 1_790_000_000)
                .unwrap();
            record
        };
        for reach in [json!([]), json!(["/work/shop"])] {
            assert!(matches!(
                verifier.verify_before_run(&with_reach(&bg, 4, reach), Some(4)),
                Err(CardError::NeedsUserPresent(4))
            ));
        }

        // 6. Same elevation at v4 signed with user-present key succeeds!
        let v4_up_elevate = signed_record(&up, "dev_mac", "bot_1", 4, "approved_ahead");
        assert!(verifier.verify_before_run(&v4_up_elevate, Some(4)).is_ok());
    }

    #[test]
    fn a_new_bot_may_start_small_with_the_background_key_and_talks_as_its_card_says() {
        let dir = tempfile::tempdir().unwrap();
        let trust = DeviceTrust::open(dir.path(), "owner_1", Arc::new(MemoryVault::new()));
        let (up, bg) = (ProofKey::generate().unwrap(), ProofKey::generate().unwrap());
        trust
            .pin_self("dev_mac", up.thumbprint(), bg.thumbprint())
            .unwrap();
        let verifier = BotCardVerifier::new(dir.path(), "owner_1", trust);
        let sign = |key: &ProofKey, version: i64, card: Value| {
            let payload = canonical_card_payload("bot_1", version, &card);
            let mut record = signed_record(key, "dev_mac", "bot_1", version, "ask");
            record.card_signature = key
                .sign_record(DOMAIN_BOT_CARD, &payload, version, 1_790_000_000)
                .unwrap();
            record.card = card;
            record
        };
        let small = json!({
            "job": "Help", "manner": "Short and plain.", "provider": "claude", "permission_mode": "ask",
            "daily_minutes_limit": 60, "daily_usd_limit_cents": 500, "default_device_id": "dev_mac",
        });
        let card = verifier
            .verify_before_run(&sign(&bg, 1, small.clone()), None)
            .unwrap();
        // The unsigned copy of the instructions beside the card is not used.
        assert_eq!(
            card.instructions.as_deref(),
            Some("Help\n\nHow you talk: Short and plain.")
        );
        // It has no list of Spaces, which is none. An empty one is every Space, in the words cards had before `*`.
        assert!(!card.scope.allows_space("any"));
        for (list, every) in [
            (json!([]), true),
            (json!(["*"]), true),
            (json!(["sp_1"]), false),
        ] {
            let mut card = small.clone();
            card["allowed_spaces"] = list;
            let spec: BotCardSpec = serde_json::from_value(card).unwrap();
            assert_eq!(scope_from_spec(&spec).allows_space("any"), every);
        }

        // Another computer confirmed version 2, and version 3 only changed the words. This one saw neither.
        let mut more = small.clone();
        more["command_line_enabled"] = json!(true);
        let second = sign(&up, 2, more.clone());
        more["job"] = json!("Help more");
        let third = sign(&bg, 3, more);
        assert_eq!(
            verifier.verify_before_run(&third, None).unwrap_err(),
            CardError::NeedsUserPresent(3)
        );
        let history = [CardVersion {
            card_version: 2,
            card: second.card.clone(),
            card_signature: second.card_signature.clone(),
            signed_by_device_id: second.signed_by_device_id.clone(),
        }];
        let card = verifier
            .verify_with_history(&third, None, &history)
            .unwrap();
        assert!(card.scope.has_command_line);
    }
}

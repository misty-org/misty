//! Signed Bot Card verification and monotonic version watermark enforcement (Milestone 4).
//!
//! Every Bot job MUST pass `BotCardVerifier::verify_before_run` before executing:
//! 1. Valid `DOMAIN_BOT_CARD` signature from a confirmed trusted device's
//!    `user_present_jkt` (background keys are refused!).
//! 2. `card_version >= local_bot_card_watermarks[account, bot_id]` (rejects server
//!    rollback or tampered copies; updates watermark atomically on valid newer card).
//! 3. Matches trigger's `card_version` (when trigger names a card version).
//! 4. Bot is not disabled, archived, or awaiting reconfirmation, and local
//!    `stop_all_bots` halt is not active.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use misty_tools::{BotCardScope, PermissionMode};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use session::{verify_signed_record, DOMAIN_BOT_CARD};
use storage::store::Store;

use crate::device_trust::DeviceTrust;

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
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub usual_space_id: Option<String>,
    #[serde(default)]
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
    provider: String,
    model: Option<String>,
    instructions: Option<String>,
    permission_mode: PermissionMode,
    daily_minutes_limit: i64,
    daily_usd_limit_cents: i64,
    spec: BotCardSpec,
    card: Value,
}

fn permission_mode_rank(mode: PermissionMode) -> u8 {
    match mode {
        PermissionMode::Ask => 1,
        PermissionMode::ApprovedAhead => 2,
        PermissionMode::Bypass => 3,
    }
}

fn vec_is_subset(next: &[String], prev: &[String]) -> bool {
    next.iter().all(|item| prev.iter().any(|p| p == item))
}

fn extra_card_fields_unchanged(next_card: &Value, prev_card: &Value) -> bool {
    const KNOWN_KEYS: &[&str] = &[
        "job",
        "provider",
        "model",
        "usual_space_id",
        "allowed_spaces",
        "allowed_projects",
        "sites",
        "open_web_enabled",
        "open_web_search_engine",
        "command_line_enabled",
        "allowed_network_hosts",
        "approved_actions",
        "permission_mode",
        "daily_minutes_limit",
        "daily_usd_limit_cents",
        "default_device_id",
        "automations_summary",
    ];
    let (Some(next_map), Some(prev_map)) = (next_card.as_object(), prev_card.as_object()) else {
        return canonicalize_value(next_card) == canonicalize_value(prev_card);
    };
    for (k, next_val) in next_map {
        if KNOWN_KEYS.contains(&k.as_str()) {
            continue;
        }
        let Some(prev_val) = prev_map.get(k) else {
            return false;
        };
        if canonicalize_value(next_val) != canonicalize_value(prev_val) {
            return false;
        }
    }
    true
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
    let instructions = (!record.instructions.trim().is_empty())
        .then(|| record.instructions.clone())
        .or_else(|| (!spec.job.trim().is_empty()).then(|| spec.job.clone()));
    (provider, model, instructions, permission_mode)
}

/// Returns true ONLY when `next` is a verified non-elevating downgrade (or identical
/// restriction) relative to the last verified card `prev` on this device.
fn is_non_elevating_downgrade(
    prev: &VerifiedCardBaseline,
    next_record: &SignedBotRecord,
    next_spec: &BotCardSpec,
) -> bool {
    let (next_provider, next_model, next_instructions, next_mode) =
        effective_card_fields(next_record, next_spec);
    if next_provider != prev.provider
        || next_model != prev.model
        || next_instructions != prev.instructions
        || next_spec.job != prev.spec.job
    {
        return false;
    }
    if permission_mode_rank(next_mode) > permission_mode_rank(prev.permission_mode) {
        return false;
    }
    let next_minutes = next_spec.daily_minutes_limit.max(1);
    let next_usd = next_spec.daily_usd_limit_cents.max(0);
    if next_minutes > prev.daily_minutes_limit || next_usd > prev.daily_usd_limit_cents {
        return false;
    }
    if next_spec.open_web_enabled && !prev.spec.open_web_enabled {
        return false;
    }
    if next_spec.command_line_enabled && !prev.spec.command_line_enabled {
        return false;
    }
    let prev_scope = scope_from_spec(&prev.spec);
    let next_scope = scope_from_spec(next_spec);
    if !vec_is_subset(&next_scope.allowed_spaces, &prev_scope.allowed_spaces)
        || !vec_is_subset(&next_spec.allowed_projects, &prev.spec.allowed_projects)
        || !vec_is_subset(
            &next_spec.allowed_network_hosts,
            &prev.spec.allowed_network_hosts,
        )
        || !vec_is_subset(&next_spec.approved_actions, &prev.spec.approved_actions)
    {
        return false;
    }
    // A card without teams on it leaves a Bot every team of its Space.
    if prev_scope.limits_teams() && !next_scope.limits_teams() {
        return false;
    }
    if next_spec.default_device_id.is_some()
        && next_spec.default_device_id != prev.spec.default_device_id
    {
        return false;
    }
    if next_spec.open_web_search_engine.is_some()
        && next_spec.open_web_search_engine != prev.spec.open_web_search_engine
    {
        return false;
    }
    for site in &next_spec.sites {
        let allowed = prev.spec.sites.iter().any(|old| {
            old.origin == site.origin
                && old.mode == site.mode
                && (!site.click_allowed || old.click_allowed)
        });
        if !allowed {
            return false;
        }
    }
    extra_card_fields_unchanged(&next_record.card, &prev.card)
}

impl VerifiedBotCard {
    /// True when this Bot is configured for open-web research (starts without private memory index).
    pub fn is_open_web_research(&self) -> bool {
        self.spec.open_web_enabled
            && self.spec.sites.iter().all(|s| s.mode == "open_web")
            && self.spec.allowed_spaces.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardError {
    BotsHalted,
    Disabled(String),
    RequiresReconfirm(String),
    TriggerVersionMismatch { trigger: i64, card: i64 },
    VersionRollback { card: i64, watermark: i64 },
    InvalidSignature(String),
    InvalidCard(String),
    Storage(String),
}

impl std::fmt::Display for CardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BotsHalted => write!(
                f,
                "All Bots are stopped on this computer. Re-enable Bots to run jobs again."
            ),
            Self::Disabled(id) => write!(f, "Bot '{id}' is disabled or archived."),
            Self::RequiresReconfirm(id) => write!(
                f,
                "Bot '{id}' needs your confirmation before it can run again."
            ),
            Self::TriggerVersionMismatch { trigger, card } => write!(
                f,
                "Job was queued for Bot card version {trigger}, but current card is version {card}."
            ),
            Self::VersionRollback { card, watermark } => write!(
                f,
                "Refused older Bot card version {card} (this computer already saw version {watermark})."
            ),
            Self::InvalidSignature(why) => write!(f, "Bot card signature invalid: {why}"),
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

fn canonicalize_value(value: &Value) -> Value {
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
    store: Store,
    trust: Arc<DeviceTrust>,
}

impl BotCardVerifier {
    pub(crate) fn new(dir: &Path, _account: &str, trust: Arc<DeviceTrust>) -> Arc<Self> {
        Arc::new(Self {
            store: Store::at(dir.join("misty.db")),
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

    /// Verifies EVERY Bot job BEFORE execution.
    pub(crate) fn verify_before_run(
        &self,
        record: &SignedBotRecord,
        trigger_card_version: Option<i64>,
    ) -> Result<VerifiedBotCard, CardError> {
        if self.trust.bots_halted() {
            return Err(CardError::BotsHalted);
        }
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
            if record.card_version != expected {
                return Err(CardError::TriggerVersionMismatch {
                    trigger: expected,
                    card: record.card_version,
                });
            }
        }
        if let Some(seen) = self.watermark(&record.id)? {
            if record.card_version < seen {
                return Err(CardError::VersionRollback {
                    card: record.card_version,
                    watermark: seen,
                });
            }
        }

        let spec: BotCardSpec = serde_json::from_value(record.card.clone())
            .map_err(|e| CardError::InvalidCard(e.to_string()))?;
        let payload = canonical_card_payload(&record.id, record.card_version, &record.card);

        // New cards and ANY permission/limit/scope elevation strictly require `user_present_jkt`.
        // `background_jkt` is accepted ONLY for a verified non-elevating downgrade relative to
        // the last verified card on this device.
        let up_jkt = self
            .trust
            .user_present_key_of(&record.signed_by_device_id)
            .map_err(|err| CardError::InvalidSignature(err.to_string()))?;
        let verified = match verify_signed_record(
            &record.card_signature,
            DOMAIN_BOT_CARD,
            &payload,
            &up_jkt,
        ) {
            Ok(v) => v,
            Err(_) => {
                let Some(prev) = self.load_baseline(&record.id) else {
                    return Err(CardError::InvalidSignature(
                        "new Bot card must be signed by a trusted device's user-present key".into(),
                    ));
                };
                if !is_non_elevating_downgrade(&prev, record, &spec) {
                    return Err(CardError::InvalidSignature(
                        "Bot card elevation requires a trusted device's user-present key".into(),
                    ));
                }
                let bg_jkt = self
                    .trust
                    .background_key_of(&record.signed_by_device_id)
                    .map_err(|err| CardError::InvalidSignature(err.to_string()))?;
                verify_signed_record(&record.card_signature, DOMAIN_BOT_CARD, &payload, &bg_jkt)
                    .map_err(|_| {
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
            provider: provider.clone(),
            model: model.clone(),
            instructions: instructions.clone(),
            permission_mode,
            daily_minutes_limit,
            daily_usd_limit_cents,
            spec: spec.clone(),
            card: record.card.clone(),
        };
        self.bump_watermark(&record.id, record.card_version)?;
        self.save_baseline(&record.id, &baseline)?;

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

pub fn scope_from_spec(spec: &BotCardSpec) -> BotCardScope {
    let mut allowed_spaces = spec.allowed_spaces.clone();
    if let Some(usual) = spec.usual_space_id.as_ref().filter(|s| !s.is_empty()) {
        if !allowed_spaces.contains(usual) {
            allowed_spaces.push(usual.clone());
        }
    }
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
        allowed_spaces,
        allowed_sites,
        allowed_projects: spec.allowed_projects.clone(),
        allowed_network_hosts: spec.allowed_network_hosts.clone(),
        approved_actions: spec.approved_actions.clone(),
        open_web_enabled: spec.open_web_enabled,
        click_allowed_sites,
        has_command_line: spec.command_line_enabled,
        has_signed_in_sites,
        can_modify_spaces,
        default_branches: vec!["main".into(), "master".into()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::realtime::{MemoryVault, Vault};
    use session::ProofKey;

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

        // Background key MUST be rejected!
        let bg_signed = signed_record(&bg, "dev_mac", "bot_1", 2, "ask");
        assert!(matches!(
            verifier.verify_before_run(&bg_signed, Some(2)),
            Err(CardError::InvalidSignature(_))
        ));

        // User-present key succeeds and advances watermark to 2.
        let v2 = signed_record(&up, "dev_mac", "bot_1", 2, "approved_ahead");
        let verified = verifier.verify_before_run(&v2, Some(2)).unwrap();
        assert_eq!(verified.card_version, 2);
        assert_eq!(verified.permission_mode, PermissionMode::ApprovedAhead);
        assert_eq!(verifier.watermark("bot_1").unwrap(), Some(2));

        // Trigger version mismatch is rejected.
        assert!(matches!(
            verifier.verify_before_run(&v2, Some(1)),
            Err(CardError::TriggerVersionMismatch {
                trigger: 1,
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
            Err(CardError::InvalidSignature(_))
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
            Err(CardError::InvalidSignature(_))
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
                Err(CardError::InvalidSignature(_))
            ));
        }

        // 6. Same elevation at v4 signed with user-present key succeeds!
        let v4_up_elevate = signed_record(&up, "dev_mac", "bot_1", 4, "approved_ahead");
        assert!(verifier.verify_before_run(&v4_up_elevate, Some(4)).is_ok());
    }
}

//! Plan limits for Claude Code, Codex, Grok, Antigravity, Cursor, Kimi, Kilo Code, OpenRouter,
//! OpenCode Go, and Hugging Face.
//!
//! * Codex: Misty starts the person's own `codex app-server` and asks it
//!   `account/rateLimits/read` (and redeems banked reset credits via `engine_codex_use_reset`);
//!   during runs, the engine adapter also hands over each `account/rateLimits/updated` notification
//!   ([`record_codex_rate_limits`]).
//! * Claude Code: Misty reads the local Claude Code OAuth credential (macOS Keychain or
//!   `~/.claude/.credentials.json`) to query Anthropic's usage endpoint directly, and falls back
//!   to passive `rate_limit_event` stream-json events ([`record_claude_rate_limit`]) when no
//!   OAuth credential is present.
//! * Cursor, Kimi, Kilo Code, OpenRouter, OpenCode Go, and Hugging Face: Misty reads each
//!   provider's local credentials/API key on this computer only and queries its official HTTPS
//!   usage/credits endpoint with strict timeouts.
//! * Grok & Antigravity: checked via each local CLI's usage subcommand (with local xAI billing
//!   fallback for Grok when `grok usage --json` reports unsupported).
//!
//! Credentials stay strictly local and are never logged, sent to Misty servers, or returned to the
//! renderer. Callers see plan labels, window percentages, credits, saved reset counts, and reset
//! times only. Each provider has a 60 s result cache, and its last good result is kept in
//! `misty.db` on this computer.

mod claude;
pub mod cli_usage;
mod codex;
mod cursor;
mod grok;
mod huggingface;
mod iso_time;
mod kilo;
mod kimi;
mod net;
mod opencode;
mod openrouter;
mod store;
#[cfg(test)]
mod tests;

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use claude::{ClaudeFailure, ClaudeOAuthSource, ClaudeSource};
use codex::{BoxFuture, CodexAppServer, CodexFailure, CodexResetOutcome, CodexSource};
use store::{GoodData, Store, CACHE_TTL_MS, REFRESH_MIN_INTERVAL_MS};

pub const KIND_SESSION: &str = "session";
pub const KIND_WEEKLY: &str = "weekly";
pub const KIND_OTHER: &str = "other";
pub const SESSION_WINDOW_SECONDS: i64 = 18_000;
pub const WEEKLY_WINDOW_SECONDS: i64 = 604_800;
const MAX_ECHOED_ID_CHARS: usize = 32;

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Credits {
    pub has_credits: bool,
    pub unlimited: bool,
    pub balance: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetCredit {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub granted_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetCredits {
    pub available_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credits: Option<Vec<ResetCredit>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderLimits {
    pub id: String,
    pub status: String,
    pub plan: Option<String>,
    pub windows: Vec<LimitWindow>,
    pub credits: Option<Credits>,
    pub using_overage: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_credits: Option<ResetCredits>,
    pub fetched_at: Option<i64>,
    pub error: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitsResponse {
    pub providers: Vec<ProviderLimits>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexUseResetResult {
    pub outcome: String,
    pub limits: ProviderLimits,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HttpLimits {
    pub plan: Option<String>,
    pub windows: Vec<LimitWindow>,
    pub credits: Option<Credits>,
    pub using_overage: Option<bool>,
    pub source: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HttpProviderFailure {
    NoCredentials(Option<String>),
    SignedOut(Option<String>),
    Offline(Option<String>),
    Error(String),
}

pub trait HttpProviderSource: Send + Sync {
    fn read_rate_limits(
        &self,
        provider: ProviderId,
    ) -> BoxFuture<'_, Result<HttpLimits, HttpProviderFailure>>;
}

pub struct LiveHttpSources;

impl HttpProviderSource for LiveHttpSources {
    fn read_rate_limits(
        &self,
        provider: ProviderId,
    ) -> BoxFuture<'_, Result<HttpLimits, HttpProviderFailure>> {
        Box::pin(async move {
            match provider {
                ProviderId::Cursor => cursor::read_rate_limits().await,
                ProviderId::Kimi => kimi::read_rate_limits().await,
                ProviderId::Kilo => kilo::read_rate_limits().await,
                ProviderId::OpenRouter => openrouter::read_rate_limits().await,
                ProviderId::OpenCode => opencode::read_rate_limits().await,
                ProviderId::HuggingFace => huggingface::read_rate_limits().await,
                ProviderId::Claude | ProviderId::Codex => {
                    Err(HttpProviderFailure::NoCredentials(None))
                }
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderId {
    Claude,
    Codex,
    Cursor,
    Kimi,
    Kilo,
    OpenRouter,
    OpenCode,
    HuggingFace,
}

impl ProviderId {
    pub const COUNT: usize = 8;
    const ALL: [ProviderId; Self::COUNT] = [
        ProviderId::Claude,
        ProviderId::Codex,
        ProviderId::Cursor,
        ProviderId::Kimi,
        ProviderId::Kilo,
        ProviderId::OpenRouter,
        ProviderId::OpenCode,
        ProviderId::HuggingFace,
    ];

    pub fn index(self) -> usize {
        match self {
            ProviderId::Claude => 0,
            ProviderId::Codex => 1,
            ProviderId::Cursor => 2,
            ProviderId::Kimi => 3,
            ProviderId::Kilo => 4,
            ProviderId::OpenRouter => 5,
            ProviderId::OpenCode => 6,
            ProviderId::HuggingFace => 7,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ProviderId::Claude => "claude",
            ProviderId::Codex => "codex",
            ProviderId::Cursor => "cursor",
            ProviderId::Kimi => "kimi",
            ProviderId::Kilo => "kilo",
            ProviderId::OpenRouter => "openrouter",
            ProviderId::OpenCode => "opencode",
            ProviderId::HuggingFace => "huggingface",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "claude" | "claude-code" => Some(ProviderId::Claude),
            "codex" => Some(ProviderId::Codex),
            "cursor" => Some(ProviderId::Cursor),
            "kimi" => Some(ProviderId::Kimi),
            "kilo" | "kilocode" => Some(ProviderId::Kilo),
            "openrouter" => Some(ProviderId::OpenRouter),
            "opencode" | "opencode-go" | "opencode2" => Some(ProviderId::OpenCode),
            "huggingface" | "hf" | "hugging-face" => Some(ProviderId::HuggingFace),
            _ => None,
        }
    }

    fn source(self) -> &'static str {
        match self {
            ProviderId::Claude => "Claude Code runs",
            ProviderId::Codex => "codex app-server",
            ProviderId::Cursor => "Cursor dashboard",
            ProviderId::Kimi => "Kimi Code API",
            ProviderId::Kilo => "Kilo Code API",
            ProviderId::OpenRouter => "OpenRouter API",
            ProviderId::OpenCode => "OpenCode Go API",
            ProviderId::HuggingFace => "Hugging Face billing",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Ok,
    NoData,
    NotInstalled,
    SignedOut,
    Offline,
    Error,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::NoData => "noData",
            Status::NotInstalled => "notInstalled",
            Status::SignedOut => "signedOut",
            Status::Offline => "offline",
            Status::Error => "error",
        }
    }
}

pub struct Env<'a> {
    pub claude: &'a dyn ClaudeSource,
    pub codex: &'a dyn CodexSource,
    pub http: &'a dyn HttpProviderSource,
    pub fetch_codex_reset_fallback: bool,
    pub now: &'a (dyn Fn() -> i64 + Send + Sync),
}

static STORE: LazyLock<Store> = LazyLock::new(|| Store::new(true));

pub(super) fn load_cli_good(id: &str) -> Option<GoodData> {
    STORE.last_good_key(id)
}

pub(super) fn save_cli_good(id: &str, good: &GoodData) {
    STORE.replace_key(id, good);
}

#[tauri::command]
pub async fn engine_usage_limits(
    providers: Option<Vec<String>>,
    refresh: Option<bool>,
) -> Result<LimitsResponse, String> {
    get(providers, refresh.unwrap_or(false)).await
}

// An older binary must fail closed instead of ignoring a flag and launching Codex.
// This command never calls lookup, even when there are no recorded CLI events.
#[tauri::command]
pub async fn engine_cached_usage_limits<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<LimitsResponse, String> {
    crate::project::person_window(&webview)?;
    let mut response = cached_from(&STORE);
    response
        .providers
        .extend(cli_usage::cached(webview.label()));
    Ok(response)
}

#[tauri::command]
pub async fn engine_codex_use_reset<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    credit_id: Option<String>,
    idempotency_key: Option<String>,
) -> Result<CodexUseResetResult, String> {
    crate::project::person_window(&webview)?;
    let clean_credit_id = match credit_id {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else if trimmed.chars().count() > 128 || trimmed.chars().any(char::is_control) {
                return Err("Invalid Codex reset credit identifier.".into());
            } else {
                Some(trimmed.to_owned())
            }
        }
        None => None,
    };
    let clean_key = match idempotency_key {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                uuid::Uuid::new_v4().to_string()
            } else if trimmed.chars().count() > 128 || trimmed.chars().any(char::is_control) {
                return Err("Invalid idempotency key.".into());
            } else {
                trimmed.to_owned()
            }
        }
        None => uuid::Uuid::new_v4().to_string(),
    };

    let outcome = codex::consume_reset_credit(clean_credit_id.as_deref(), &clean_key).await?;
    match outcome {
        CodexResetOutcome::Reset => {
            let limits = force_refresh_codex().await;
            Ok(CodexUseResetResult {
                outcome: outcome.as_str().into(),
                limits,
            })
        }
        CodexResetOutcome::NothingToReset => Err(
            "No Codex usage limit is currently reached, so your saved reset was not spent.".into(),
        ),
        CodexResetOutcome::NoCredit => Err("No saved Codex resets remain.".into()),
        CodexResetOutcome::AlreadyRedeemed => {
            Err("That saved Codex reset has already been used.".into())
        }
    }
}

async fn force_refresh_codex() -> ProviderLimits {
    let env = Env {
        claude: &ClaudeOAuthSource,
        codex: &CodexAppServer,
        http: &LiveHttpSources,
        fetch_codex_reset_fallback: true,
        now: &system_now_ms,
    };
    let slot = STORE.slot(ProviderId::Codex);
    let mut state = slot.state.lock().await;
    let result = fetch_codex(&env, &STORE).await;
    state.last_result = Some((result.clone(), (env.now)()));
    slot.bump();
    result
}

pub async fn get(providers: Option<Vec<String>>, refresh: bool) -> Result<LimitsResponse, String> {
    let ids = resolve_ids(providers)?;
    let env = Env {
        claude: &ClaudeOAuthSource,
        codex: &CodexAppServer,
        http: &LiveHttpSources,
        fetch_codex_reset_fallback: true,
        now: &system_now_ms,
    };
    Ok(lookup(&env, &STORE, &ids, refresh).await)
}

fn cached_from(store: &Store) -> LimitsResponse {
    LimitsResponse {
        providers: ProviderId::ALL
            .into_iter()
            .map(|provider| match store.last_good(provider) {
                Some(good) => View::new(provider, Status::Ok).data(Some(&good)).build(),
                None => View::new(provider, Status::NoData).build(),
            })
            .collect(),
    }
}

pub fn record_claude_rate_limit(event: &Value) {
    record_claude_into(&STORE, event, system_now_ms());
}

pub fn record_codex_rate_limits(params: &Value) {
    record_codex_into(&STORE, params, system_now_ms());
}

pub fn record_claude_into(store: &Store, event: &Value, now: i64) {
    let Some(update) = claude::parse_event(event) else {
        return;
    };
    store.merge(
        ProviderId::Claude,
        update.windows,
        None,
        None,
        Some(update.using_overage),
        None,
        now,
    );
}

pub fn record_codex_into(store: &Store, params: &Value, now: i64) {
    let Some(parsed) = codex::parse_update(params, now) else {
        return;
    };
    store.merge(
        ProviderId::Codex,
        parsed.windows,
        parsed.plan,
        parsed.credits,
        None,
        parsed.reset_credits,
        now,
    );
}

fn resolve_ids(requested: Option<Vec<String>>) -> Result<Vec<ProviderId>, String> {
    let Some(requested) = requested else {
        return Ok(ProviderId::ALL.to_vec());
    };
    let mut ids: Vec<ProviderId> = Vec::new();
    for raw in &requested {
        let Some(id) = ProviderId::parse(raw.trim()) else {
            let shown: String = raw.chars().take(MAX_ECHOED_ID_CHARS).collect();
            return Err(format!("Misty has no plan limits for {shown:?}."));
        };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

fn system_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

async fn lookup(env: &Env<'_>, store: &Store, ids: &[ProviderId], refresh: bool) -> LimitsResponse {
    let lookups = ids.iter().map(|id| resolve(env, store, *id, refresh));
    LimitsResponse {
        providers: futures_util::future::join_all(lookups).await,
    }
}

async fn resolve(
    env: &Env<'_>,
    store: &Store,
    provider: ProviderId,
    refresh: bool,
) -> ProviderLimits {
    let slot = store.slot(provider);
    let seen_generation = slot.generation();
    let mut state = slot.state.lock().await;
    let now = (env.now)();
    if slot.generation() != seen_generation {
        if let Some((result, _)) = &state.last_result {
            return result.clone();
        }
    }
    let max_age = if refresh {
        REFRESH_MIN_INTERVAL_MS
    } else {
        CACHE_TTL_MS
    };
    if let Some(cached) = cached_result(store, provider, &state.last_result, now, max_age) {
        return cached;
    }
    let result = match provider {
        ProviderId::Claude => fetch_claude(env, store).await,
        ProviderId::Codex => fetch_codex(env, store).await,
        other => fetch_http_provider(env, store, other).await,
    };
    state.last_result = Some((result.clone(), (env.now)()));
    slot.bump();
    result
}

fn cached_result(
    store: &Store,
    provider: ProviderId,
    last_result: &Option<(ProviderLimits, i64)>,
    now: i64,
    max_age_ms: i64,
) -> Option<ProviderLimits> {
    let fresh = |at: i64| now >= at && now - at < max_age_ms;
    match last_result {
        Some((result, at)) => {
            if store
                .last_good(provider)
                .is_some_and(|good| good.fetched_at > *at)
            {
                return None;
            }
            fresh(*at).then(|| result.clone())
        }
        None => store
            .last_good(provider)
            .filter(|good| fresh(good.fetched_at))
            .map(|good| View::new(provider, Status::Ok).data(Some(&good)).build()),
    }
}

async fn fetch_claude(env: &Env<'_>, store: &Store) -> ProviderLimits {
    let provider = ProviderId::Claude;
    let last_good = store.last_good(provider);
    let stale = |status: Status| View::new(provider, status).data(last_good.as_ref());
    let parsed = match env.claude.read_rate_limits().await {
        Ok(parsed) => parsed,
        Err(ClaudeFailure::NoCredentials) => {
            return match last_good {
                Some(good) => View::new(provider, Status::Ok).data(Some(&good)).build(),
                None => View::new(provider, Status::NoData).build(),
            };
        }
        Err(ClaudeFailure::SignedOut(detail)) => {
            return View::new(provider, Status::SignedOut)
                .error_opt(detail)
                .build();
        }
        Err(ClaudeFailure::Offline(detail)) => {
            return stale(Status::Offline).error_opt(detail).build();
        }
        Err(ClaudeFailure::Error(reason)) => return stale(Status::Error).error(&reason).build(),
    };
    let now = (env.now)();
    let good = GoodData {
        plan: parsed.plan,
        windows: parsed.windows,
        credits: None,
        using_overage: parsed.using_overage,
        reset_credits: None,
        fetched_at: now,
    };
    store.replace(provider, &good);
    View::new(provider, Status::Ok)
        .data(Some(&good))
        .source("Claude OAuth")
        .build()
}

async fn fetch_codex(env: &Env<'_>, store: &Store) -> ProviderLimits {
    let provider = ProviderId::Codex;
    let last_good = store.last_good(provider);
    let stale = |status: Status| View::new(provider, status).data(last_good.as_ref());
    let body = match env.codex.read_rate_limits().await {
        Ok(body) => body,
        Err(CodexFailure::NotInstalled) => {
            return View::new(provider, Status::NotInstalled).build()
        }
        Err(CodexFailure::SignedOut) => return View::new(provider, Status::SignedOut).build(),
        Err(CodexFailure::Offline(detail)) => {
            return stale(Status::Offline).error_opt(detail).build()
        }
        Err(CodexFailure::Error(reason)) => return stale(Status::Error).error(&reason).build(),
    };
    let now = (env.now)();
    let Some(mut parsed) = codex::parse_read(&body, now) else {
        return stale(Status::Error).error("unexpected answer").build();
    };
    if parsed.reset_credits.is_none() && env.fetch_codex_reset_fallback {
        parsed.reset_credits = codex::fetch_reset_credits_fallback().await;
    }
    let good = GoodData {
        plan: parsed.plan,
        windows: parsed.windows,
        credits: parsed.credits,
        using_overage: None,
        reset_credits: parsed.reset_credits,
        fetched_at: now,
    };
    store.replace(provider, &good);
    View::new(provider, Status::Ok).data(Some(&good)).build()
}

async fn fetch_http_provider(env: &Env<'_>, store: &Store, provider: ProviderId) -> ProviderLimits {
    let last_good = store.last_good(provider);
    let stale = |status: Status| View::new(provider, status).data(last_good.as_ref());
    let parsed = match env.http.read_rate_limits(provider).await {
        Ok(parsed) => parsed,
        Err(HttpProviderFailure::NoCredentials(hint)) => {
            return match last_good {
                Some(good) => View::new(provider, Status::Ok).data(Some(&good)).build(),
                None => View::new(provider, Status::NoData).error_opt(hint).build(),
            };
        }
        Err(HttpProviderFailure::SignedOut(detail)) => {
            return View::new(provider, Status::SignedOut)
                .error_opt(detail)
                .build();
        }
        Err(HttpProviderFailure::Offline(detail)) => {
            return stale(Status::Offline).error_opt(detail).build();
        }
        Err(HttpProviderFailure::Error(reason)) => {
            return stale(Status::Error).error(&reason).build()
        }
    };
    let now = (env.now)();
    let good = GoodData {
        plan: parsed.plan,
        windows: parsed.windows,
        credits: parsed.credits,
        using_overage: parsed.using_overage,
        reset_credits: None,
        fetched_at: now,
    };
    store.replace(provider, &good);
    View::new(provider, Status::Ok)
        .data(Some(&good))
        .source(parsed.source)
        .build()
}

struct View<'a> {
    provider: ProviderId,
    status: Status,
    data: Option<&'a GoodData>,
    error: Option<String>,
    source: Option<String>,
}

impl<'a> View<'a> {
    fn new(provider: ProviderId, status: Status) -> Self {
        Self {
            provider,
            status,
            data: None,
            error: None,
            source: None,
        }
    }

    fn data(self, data: Option<&'a GoodData>) -> Self {
        Self { data, ..self }
    }

    fn error(self, reason: &str) -> Self {
        Self {
            error: Some(reason.to_string()),
            ..self
        }
    }

    fn error_opt(self, reason: Option<String>) -> Self {
        Self {
            error: reason,
            ..self
        }
    }

    fn source(self, source: &str) -> Self {
        Self {
            source: Some(source.to_string()),
            ..self
        }
    }

    fn build(self) -> ProviderLimits {
        ProviderLimits {
            id: self.provider.as_str().to_string(),
            status: self.status.as_str().to_string(),
            plan: self.data.and_then(|d| d.plan.clone()),
            windows: self.data.map(|d| d.windows.clone()).unwrap_or_default(),
            credits: self.data.and_then(|d| d.credits.clone()),
            using_overage: self.data.and_then(|d| d.using_overage),
            reset_credits: self.data.and_then(|d| d.reset_credits.clone()),
            fetched_at: self.data.map(|d| d.fetched_at),
            error: self.error,
            source: self
                .source
                .unwrap_or_else(|| self.provider.source().to_string()),
        }
    }
}

/// Percent from a JSON number (or numeric string), clamped to 0..=100.
// Mirrors TokenTracker (MIT): clampPercent.
pub fn clamp_percent(value: &Value) -> Option<f64> {
    let raw = match value {
        Value::Number(n) => n.as_f64()?,
        Value::String(text) => text.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    raw.is_finite().then(|| clamp_f64(raw))
}

pub fn clamp_f64(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 100.0)
    }
}

/// `plus` → "Plus", `pro_lite` → "Pro Lite"; placeholders → `None`.
// Mirrors TokenTracker (MIT): normalizePlanLabel drops "none"/"unknown"
// (but "free" is kept: the limits page labels free plans).
pub fn title_case(raw: &str) -> Option<String> {
    let words: Vec<String> = raw
        .split(|c: char| c == '_' || c == '-' || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
            first.unwrap_or_default() + &chars.as_str().to_lowercase()
        })
        .collect();
    let label = words.join(" ");
    let lower = label.to_ascii_lowercase();
    if label.is_empty() || lower == "none" || lower == "unknown" {
        return None;
    }
    Some(label)
}

pub fn timestamp_ms(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => {
            let raw = n.as_f64().filter(|v| v.is_finite() && *v > 0.0)?;
            let ms = if raw < 1e12 { raw * 1000.0 } else { raw };
            Some(ms as i64)
        }
        Value::String(text) => iso_time::parse_iso_ms(text),
        _ => None,
    }
}

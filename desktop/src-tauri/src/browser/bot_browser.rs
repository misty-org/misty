//! Per-Bot Browser Management Commands (Milestones 8 & 14).
//!
//! Provides owner-only controls for Bot browsing profiles (`private-bot-<bot_id>`):
//! - `bot_browser_sites_list`: lists configured sites, sign-in health, and per-site click opt-in.
//! - `bot_browser_open_signin`: opens an owner-only detached tab (pop-ups enabled, never readable
//!   by agents) in the Bot's isolated in-memory profile, hydrated from `BotProfileVault`.
//! - `bot_browser_clear_signin`: purges sealed cookies & live cookies for an origin and marks
//!   the site `never_signed_in`.
//! - `bot_browser_set_click_allowed`: toggles M14 per-site opt-in clicking in `local_bot_sites`
//!   and syncs immediately to `BotNetworkLockRegistry`.
//! - `bot_browser_watch_frame`: RAM-only screenshot capture for Watch Live — returns
//!   `is_signin_page: true` with empty `png_base64` on sign-in/password/OTP pages so credentials
//!   are NEVER captured or streamed.
//! - `bot_browser_take_over`: pauses or resumes Bot browser execution for a Bot.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use misty_cef::bot_network_lock::{
    detect_auth_required, BotNetworkLockRegistry, BotNetworkPolicy, SiteAuthState,
};
use misty_cef::bot_profile::{BotBrowserProfileKind, BotProfileVault, SealedBotCookie};
use misty_cef::cookies::{self, OutsideCookie, SiteCookie};
use misty_cef::tab::{TabBounds, TabCreateSpec};
use misty_cef::CefBrowserManager;
use rand::Rng;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::json;
use storage::store::Store;
use tauri::{AppHandle, Emitter, Manager, State, Webview};
use url::Url;

use crate::app::runtime::MistyRuntime;
use crate::browser::agent_pages::page::AgentPage;
use crate::project::person_window;

const VAULT_KEY_SERVICE: &str = "com.mistysys.desktop.bot-vault";
const VAULT_KEY_SLOT: &str = "master-key";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotSiteStatus {
    pub origin: String,
    pub mode: String,
    pub status: String,
    pub click_allowed: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotWatchFrame {
    pub bot_id: String,
    pub tab_id: String,
    pub url: String,
    pub title: String,
    pub is_signin_page: bool,
    pub png_base64: String,
    pub captured_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpenSignInResult {
    pub tab_id: String,
}

static SIGNIN_TABS: LazyLock<Mutex<HashMap<String, (String, String)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static PAUSED_BOTS: LazyLock<Mutex<HashSet<(String, String)>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

static VAULT_KEY_CACHE: LazyLock<Mutex<Option<[u8; 32]>>> = LazyLock::new(|| Mutex::new(None));

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn validate_id(raw: &str, label: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(format!("Invalid {label}."));
    }
    Ok(trimmed.to_owned())
}

fn normalize_origin(raw: &str) -> Result<(String, String), String> {
    let trimmed = raw.trim();
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme).map_err(|_| "Enter a valid site origin.".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http and https site origins are supported.".to_owned());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Site origin is missing a host.".to_owned())?
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let origin = parsed.origin().ascii_serialization();
    Ok((origin, host))
}

fn profiles_root() -> PathBuf {
    ::files::paths::misty_home_dir().map_or_else(
        || std::env::temp_dir().join("profiles"),
        |home| storage::browser_profiles::open(&home),
    )
}

fn load_or_create_vault_key() -> Result<[u8; 32], String> {
    if let Some(cached) = VAULT_KEY_CACHE.lock().ok().and_then(|slot| *slot) {
        return Ok(cached);
    }
    let key: [u8; 32] = match storage::keychain::load(VAULT_KEY_SERVICE, VAULT_KEY_SLOT)
        .map_err(|e| format!("Could not read Bot vault key: {e}"))?
    {
        Some(encoded) => {
            let decoded = STANDARD_NO_PAD
                .decode(encoded.trim())
                .map_err(|_| "Bot vault key is damaged.".to_owned())?;
            decoded
                .try_into()
                .map_err(|_| "Bot vault key has invalid length.".to_owned())?
        }
        None => {
            let mut bytes = [0u8; 32];
            rand::rng().fill_bytes(&mut bytes);
            storage::keychain::store(
                VAULT_KEY_SERVICE,
                VAULT_KEY_SLOT,
                &STANDARD_NO_PAD.encode(bytes),
            )
            .map_err(|e| format!("Could not seal Bot vault key: {e}"))?;
            bytes
        }
    };
    if let Ok(mut slot) = VAULT_KEY_CACHE.lock() {
        *slot = Some(key);
    }
    Ok(key)
}

fn domain_matches_host(cookie_domain: &str, host: &str) -> bool {
    let clean_cookie = cookie_domain
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let clean_host = host
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if clean_cookie.is_empty() || clean_host.is_empty() {
        return false;
    }
    clean_cookie == clean_host
        || clean_host.ends_with(&format!(".{clean_cookie}"))
        || clean_cookie.ends_with(&format!(".{clean_host}"))
}

pub(crate) fn is_signin_tab(tab_id: &str) -> bool {
    SIGNIN_TABS
        .lock()
        .ok()
        .is_some_and(|map| map.contains_key(tab_id))
}

pub(crate) fn signin_tab_bot_id(tab_id: &str) -> Option<String> {
    SIGNIN_TABS
        .lock()
        .ok()
        .and_then(|map| map.get(tab_id).map(|(bot_id, _)| bot_id.clone()))
}

pub(crate) fn take_signin_tab(tab_id: &str) -> Option<(String, String)> {
    SIGNIN_TABS
        .lock()
        .ok()
        .and_then(|mut map| map.remove(tab_id))
}

pub(crate) fn is_bot_paused(account_id: &str, bot_id: &str) -> bool {
    PAUSED_BOTS
        .lock()
        .ok()
        .is_some_and(|set| set.contains(&(account_id.to_owned(), bot_id.to_owned())))
}

pub(crate) fn pause_all_for_account(app: &AppHandle, account_id: &str) {
    let store = app
        .try_state::<MistyRuntime>()
        .map(|rt| rt.environment.store());
    let bot_ids: Vec<String> = store
        .and_then(|s| crate::sessions::bots::list_bots(&s, account_id).ok())
        .map(|bots| bots.into_iter().map(|b| b.bot_id).collect())
        .unwrap_or_default();

    for bot_id in bot_ids {
        set_bot_paused(app, account_id, &bot_id, true);
    }
}

fn set_bot_paused(app: &AppHandle, account_id: &str, bot_id: &str, paused: bool) {
    if let Ok(mut set) = PAUSED_BOTS.lock() {
        let key = (account_id.to_owned(), bot_id.to_owned());
        if paused {
            set.insert(key);
        } else {
            set.remove(&key);
        }
    }
    for run_id in crate::engines::runs::live_run_ids_for_bot(account_id, bot_id) {
        crate::agents::run_control::take_over::hold(&run_id, paused);
    }
    if let Some(cef) = CefBrowserManager::global() {
        if let Ok(profile_id) = (BotBrowserProfileKind::MySites {
            bot_id: bot_id.to_owned(),
        })
        .profile_id()
        {
            for tab in cef.tabs.list() {
                if tab.profile_id == profile_id {
                    let _ = cef.tabs.set_human_in_control(&tab.id, paused);
                }
            }
        }
    }
    let _ = app.emit(
        "misty://bot-browser-take-over",
        json!({
            "accountId": account_id,
            "botId": bot_id,
            "paused": paused,
        }),
    );
}

pub(crate) fn list_sites_in_store(
    store: &Store,
    account_id: &str,
    bot_id: &str,
    lock_registry: Option<&BotNetworkLockRegistry>,
) -> Result<Vec<BotSiteStatus>, String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT origin, mode, status, click_allowed, updated_at
             FROM local_bot_sites
             WHERE account = ?1 AND bot_id = ?2
             ORDER BY origin ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![account_id, bot_id], |row| {
            Ok(BotSiteStatus {
                origin: row.get(0)?,
                mode: row.get(1)?,
                status: row.get(2)?,
                click_allowed: row.get::<_, i64>(3)? != 0,
                updated_at: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let mut site = row.map_err(|e| e.to_string())?;
        if let Some(registry) = lock_registry {
            if let Ok((_, host)) = normalize_origin(&site.origin) {
                if matches!(
                    registry.auth_state(bot_id, &host),
                    Some(SiteAuthState::AuthRequired { .. })
                ) {
                    site.status = "needs_you".to_owned();
                }
            }
        }
        out.push(site);
    }
    Ok(out)
}

fn upsert_site_status(
    store: &Store,
    account_id: &str,
    bot_id: &str,
    origin: &str,
    mode: &str,
    status: &str,
) -> Result<(), String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let now = now_secs();
    conn.execute(
        "INSERT INTO local_bot_sites (account, bot_id, origin, mode, status, click_allowed, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)
         ON CONFLICT (account, bot_id, origin) DO UPDATE SET
             mode = excluded.mode,
             status = excluded.status,
             updated_at = excluded.updated_at",
        params![account_id, bot_id, origin, mode, status, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn set_click_allowed_in_store(
    store: &Store,
    account_id: &str,
    bot_id: &str,
    origin: &str,
    click_allowed: bool,
) -> Result<Vec<BotSiteStatus>, String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let now = now_secs();
    conn.execute(
        "INSERT INTO local_bot_sites (account, bot_id, origin, mode, status, click_allowed, updated_at)
         VALUES (?1, ?2, ?3, 'my_sites', 'never_signed_in', ?4, ?5)
         ON CONFLICT (account, bot_id, origin) DO UPDATE SET
             click_allowed = excluded.click_allowed,
             updated_at = excluded.updated_at",
        params![account_id, bot_id, origin, i64::from(click_allowed), now],
    )
    .map_err(|e| e.to_string())?;
    drop(conn);
    list_sites_in_store(store, account_id, bot_id, None)
}

pub(crate) fn sync_bot_network_lock(
    registry: &BotNetworkLockRegistry,
    tabs: &[misty_cef::tab::TabSnapshot],
    bot_id: &str,
    sites: &[BotSiteStatus],
) {
    let Ok(profile_id) = (BotBrowserProfileKind::MySites {
        bot_id: bot_id.to_owned(),
    })
    .profile_id() else {
        return;
    };
    let allowed_hosts: Vec<String> = sites
        .iter()
        .filter_map(|s| normalize_origin(&s.origin).ok().map(|(_, host)| host))
        .collect();
    let click_hosts: Vec<String> = sites
        .iter()
        .filter(|s| s.click_allowed)
        .filter_map(|s| normalize_origin(&s.origin).ok().map(|(_, host)| host))
        .collect();

    for tab in tabs
        .iter()
        .filter(|t| t.profile_id == profile_id && t.is_agent_tab)
    {
        let mut policy = BotNetworkPolicy::my_sites_look_only(bot_id, allowed_hosts.clone());
        if !click_hosts.is_empty() {
            policy = policy.with_per_site_click(click_hosts.clone(), Vec::new());
        }
        if !tab.url.is_empty() {
            policy.on_navigation(&tab.url);
        }
        registry.register_tab(&tab.id, policy);
    }
}

pub(crate) fn persist_cookies_to_vault(
    vault: &BotProfileVault,
    master_key: &[u8; 32],
    bot_id: &str,
    live_cookies: Option<Vec<SealedBotCookie>>,
) -> Result<(), String> {
    let kind = BotBrowserProfileKind::MySites {
        bot_id: bot_id.to_owned(),
    };
    let mut state = vault.load_state(&kind, master_key)?;
    if let Some(cookies) = live_cookies {
        if !cookies.is_empty() || state.cookies.is_empty() {
            state.cookies = cookies;
        }
    }
    vault.save_state(&kind, master_key, &state)
}

/// Captures live cookies from the Bot's in-memory CEF profile (when initialized)
/// and seals the updated `BotSiteState` into `BotProfileVault` with the local master key
/// so saved Bot sign-ins persist across desktop restarts.
pub(crate) async fn persist_bot_profile_state(app: &AppHandle, bot_id: &str) -> Result<(), String> {
    let bot = validate_id(bot_id, "bot_id")?;
    let profile_id = (BotBrowserProfileKind::MySites {
        bot_id: bot.clone(),
    })
    .profile_id()?;

    let live_cookies = if let Some(cef) = CefBrowserManager::global().filter(|m| m.is_initialized())
    {
        let profile_for_read = profile_id.clone();
        let (tx, rx) = tokio::sync::oneshot::channel::<Vec<SiteCookie>>();
        let scheduled = app.run_on_main_thread(move || {
            if cookies::read(&cef, &profile_for_read, move |found| {
                let _ = tx.send(found);
            })
            .is_err()
            {
                // Channel drops and timeout/err falls back cleanly.
            }
        });
        if scheduled.is_ok() {
            match tokio::time::timeout(Duration::from_secs(5), rx).await {
                Ok(Ok(found)) => Some(
                    found
                        .iter()
                        .map(|c| SealedBotCookie::from(&c.to_outside_cookie()))
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            }
        } else {
            None
        }
    } else {
        None
    };

    let vault_root = profiles_root();
    tokio::task::spawn_blocking(move || {
        let key = load_or_create_vault_key()?;
        let vault = BotProfileVault::new(&vault_root);
        persist_cookies_to_vault(&vault, &key, &bot, live_cookies)
    })
    .await
    .map_err(|e| format!("Could not save Bot cookie vault: {e}"))?
}

pub(crate) fn persist_bot_profile_state_best_effort(app: AppHandle, bot_id: String) {
    tauri::async_runtime::spawn(async move {
        if let Err(err) = persist_bot_profile_state(&app, &bot_id).await {
            eprintln!("Could not seal Bot browser state for `{bot_id}`: {err}");
        }
    });
}

pub(crate) fn clear_origin_in_vault(
    vault: &BotProfileVault,
    master_key: &[u8; 32],
    bot_id: &str,
    origin: &str,
    host: &str,
) -> Result<(), String> {
    let kind = BotBrowserProfileKind::MySites {
        bot_id: bot_id.to_owned(),
    };
    let mut state = vault.load_state(&kind, master_key)?;
    state
        .cookies
        .retain(|cookie| !domain_matches_host(&cookie.domain, host));
    state.local_storage.retain(|stored_origin, _| {
        !stored_origin.eq_ignore_ascii_case(origin)
            && Url::parse(stored_origin)
                .ok()
                .and_then(|u| u.host_str().map(|h| !domain_matches_host(h, host)))
                .unwrap_or(true)
    });
    if state.cookies.is_empty() && state.local_storage.is_empty() {
        vault.wipe(bot_id)?;
    } else {
        vault.save_state(&kind, master_key, &state)?;
    }
    Ok(())
}

pub(crate) fn is_signin_page_url(tab_id: &str, raw_url: &str, has_password_or_otp: bool) -> bool {
    if is_signin_tab(tab_id) || has_password_or_otp {
        return true;
    }
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return false;
    }
    let host = Url::parse(trimmed)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default();
    if detect_auth_required(&host, trimmed, trimmed, None, has_password_or_otp).is_some() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    [
        "/login",
        "/signin",
        "/sign-in",
        "/sign_in",
        "/auth/",
        "/oauth",
        "/sso",
        "/saml",
        "/mfa",
        "/2fa",
        "/otp",
        "/password",
        "accounts.google.com",
        "login.microsoftonline.com",
        "okta.com/login",
        "auth0.com/u/login",
    ]
    .iter()
    .any(|token| lower.contains(token))
}

fn sanitize_watch_url(raw_url: &str, is_signin: bool) -> String {
    if !is_signin {
        return raw_url.to_owned();
    }
    match Url::parse(raw_url) {
        Ok(mut parsed) => {
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => raw_url.to_owned(),
    }
}

#[tauri::command]
pub async fn bot_browser_sites_list(
    webview: Webview,
    runtime: State<'_, MistyRuntime>,
    account_id: String,
    bot_id: String,
) -> Result<Vec<BotSiteStatus>, String> {
    person_window(&webview)?;
    let account = validate_id(&account_id, "account_id")?;
    let bot = validate_id(&bot_id, "bot_id")?;
    let store = runtime.environment.store();
    tokio::task::spawn_blocking(move || {
        let cef = CefBrowserManager::global();
        let lock_reg = cef.as_ref().map(|m| m.bot_network_lock.as_ref());
        list_sites_in_store(&store, &account, &bot, lock_reg)
    })
    .await
    .map_err(|e| format!("Failed to list Bot sites: {e}"))?
}

#[tauri::command]
pub async fn bot_browser_open_signin(
    webview: Webview,
    app: AppHandle,
    runtime: State<'_, MistyRuntime>,
    account_id: String,
    bot_id: String,
    origin: String,
) -> Result<OpenSignInResult, String> {
    person_window(&webview)?;
    let account = validate_id(&account_id, "account_id")?;
    let bot = validate_id(&bot_id, "bot_id")?;
    let (canonical_origin, _host) = normalize_origin(&origin)?;

    let kind = BotBrowserProfileKind::MySites {
        bot_id: bot.clone(),
    };
    let profile_id = kind.profile_id()?;
    let tab_id = format!("bot-signin-{}-{}", bot, uuid::Uuid::new_v4().simple());

    // Hydrate sealed cookies from BotProfileVault into the Bot's in-memory CEF profile.
    let vault_root = profiles_root();
    let bot_for_vault = bot.clone();
    let sealed_state = tokio::task::spawn_blocking(move || {
        let key = load_or_create_vault_key()?;
        let vault = BotProfileVault::new(&vault_root);
        vault.load_state(
            &BotBrowserProfileKind::MySites {
                bot_id: bot_for_vault,
            },
            &key,
        )
    })
    .await
    .map_err(|e| format!("Could not open Bot cookie vault: {e}"))??;

    if let Some(cef) = CefBrowserManager::global().filter(|m| m.is_initialized()) {
        if !sealed_state.cookies.is_empty() {
            let site_cookies: Vec<SiteCookie> = sealed_state
                .cookies
                .into_iter()
                .map(OutsideCookie::from)
                .map(SiteCookie::from)
                .collect();
            let profile_for_cookies = profile_id.clone();
            let (tx, rx) = tokio::sync::oneshot::channel::<usize>();
            let _ = app.run_on_main_thread(move || {
                let _ = cookies::write(&cef, &profile_for_cookies, site_cookies, move |count| {
                    let _ = tx.send(count);
                });
            });
            let _ = tokio::time::timeout(Duration::from_secs(5), rx).await;
        }

        // Open an owner-only detached tab (`is_agent_tab: false`, pop-ups enabled, never readable by agent).
        let window = webview.window();
        let spec = TabCreateSpec {
            id: tab_id.clone(),
            url: canonical_origin.clone(),
            profile_id: profile_id.clone(),
            bounds: TabBounds {
                x: 0.0,
                y: 0.0,
                width: 1024.0,
                height: 768.0,
            },
            scope_id: format!("bot-signin:{bot}"),
            headless: false,
            is_agent_tab: false,
            start_script: String::new(),
        };
        let _ = crate::browser::cef_bridge::create_tab(&app, window, spec).await?;
    }

    if let Ok(mut tabs) = SIGNIN_TABS.lock() {
        tabs.insert(tab_id.clone(), (bot.clone(), canonical_origin.clone()));
    }

    let store = runtime.environment.store();
    let origin_for_db = canonical_origin.clone();
    let bot_for_db = bot.clone();
    tokio::task::spawn_blocking(move || {
        upsert_site_status(
            &store,
            &account,
            &bot_for_db,
            &origin_for_db,
            "my_sites",
            "signed_in",
        )
    })
    .await
    .map_err(|e| format!("Failed to update Bot site status: {e}"))??;

    // Seal the Bot's in-memory sign-in profile state so cookies persist across restarts.
    persist_bot_profile_state(&app, &bot).await?;

    Ok(OpenSignInResult { tab_id })
}

#[tauri::command]
pub async fn bot_browser_clear_signin(
    webview: Webview,
    app: AppHandle,
    runtime: State<'_, MistyRuntime>,
    account_id: String,
    bot_id: String,
    origin: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let account = validate_id(&account_id, "account_id")?;
    let bot = validate_id(&bot_id, "bot_id")?;
    let (canonical_origin, host) = normalize_origin(&origin)?;

    let profile_id = (BotBrowserProfileKind::MySites {
        bot_id: bot.clone(),
    })
    .profile_id()?;

    // 1. Purge sealed cookies & storage for this origin from BotProfileVault.
    let vault_root = profiles_root();
    let (bot_v, origin_v, host_v) = (bot.clone(), canonical_origin.clone(), host.clone());
    tokio::task::spawn_blocking(move || {
        let key = load_or_create_vault_key()?;
        let vault = BotProfileVault::new(&vault_root);
        clear_origin_in_vault(&vault, &key, &bot_v, &origin_v, &host_v)
    })
    .await
    .map_err(|e| format!("Could not purge Bot vault cookies: {e}"))??;

    // 2. Purge live cookies from the Bot's in-memory CEF profile when Chromium is running.
    if let Some(cef) = CefBrowserManager::global().filter(|m| m.is_initialized()) {
        let host_for_cef = host.clone();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let _ = app.run_on_main_thread(move || {
            let _ = cookies::remove(
                &cef,
                &profile_id,
                move |domain| domain_matches_host(domain, &host_for_cef),
                move || {
                    let _ = tx.send(());
                },
            );
        });
        let _ = tokio::time::timeout(Duration::from_secs(5), rx).await;
    }

    // 3. Record `never_signed_in` in `local_bot_sites`.
    let store = runtime.environment.store();
    tokio::task::spawn_blocking(move || {
        upsert_site_status(
            &store,
            &account,
            &bot,
            &canonical_origin,
            "my_sites",
            "never_signed_in",
        )
    })
    .await
    .map_err(|e| format!("Failed to update cleared Bot site status: {e}"))??;

    Ok(())
}

#[tauri::command]
pub async fn bot_browser_set_click_allowed(
    webview: Webview,
    runtime: State<'_, MistyRuntime>,
    account_id: String,
    bot_id: String,
    origin: String,
    click_allowed: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    let account = validate_id(&account_id, "account_id")?;
    let bot = validate_id(&bot_id, "bot_id")?;
    let (canonical_origin, _host) = normalize_origin(&origin)?;

    let store = runtime.environment.store();
    let bot_for_sync = bot.clone();
    let sites = tokio::task::spawn_blocking(move || {
        set_click_allowed_in_store(&store, &account, &bot, &canonical_origin, click_allowed)
    })
    .await
    .map_err(|e| format!("Failed to update Bot site click setting: {e}"))??;

    if let Some(cef) = CefBrowserManager::global() {
        let tabs = cef.tabs.list();
        sync_bot_network_lock(&cef.bot_network_lock, &tabs, &bot_for_sync, &sites);
    }
    Ok(())
}

#[tauri::command]
pub async fn bot_browser_watch_frame(
    webview: Webview,
    app: AppHandle,
    account_id: String,
    bot_id: String,
) -> Result<Option<BotWatchFrame>, String> {
    person_window(&webview)?;
    let _account = validate_id(&account_id, "account_id")?;
    let bot = validate_id(&bot_id, "bot_id")?;

    let Some(cef) = CefBrowserManager::global() else {
        return Ok(None);
    };
    let profile_id = (BotBrowserProfileKind::MySites {
        bot_id: bot.clone(),
    })
    .profile_id()?;
    let bot_scope_prefix = format!("bot:{bot}");
    let signin_scope = format!("bot-signin:{bot}");

    let tabs = cef.tabs.list();
    let active_tab = tabs
        .iter()
        .find(|t| t.profile_id == profile_id && t.is_agent_tab)
        .or_else(|| {
            tabs.iter().find(|t| {
                t.profile_id == profile_id
                    || t.scope_id.starts_with(&bot_scope_prefix)
                    || t.scope_id == signin_scope
            })
        })
        .cloned();

    let Some(tab) = active_tab else {
        return Ok(None);
    };

    let captured_at = now_secs();
    if is_signin_page_url(&tab.id, &tab.url, false) {
        return Ok(Some(BotWatchFrame {
            bot_id: bot,
            tab_id: tab.id,
            url: sanitize_watch_url(&tab.url, true),
            title: tab.title,
            is_signin_page: true,
            png_base64: String::new(),
            captured_at,
        }));
    }

    // Probe DOM for password/OTP fields before capturing a RAM-only PNG frame.
    let page = match AgentPage::open(&app, &tab.id) {
        Ok(page) => page,
        Err(_) => {
            return Ok(Some(BotWatchFrame {
                bot_id: bot,
                tab_id: tab.id,
                url: tab.url,
                title: tab.title,
                is_signin_page: false,
                png_base64: String::new(),
                captured_at,
            }));
        }
    };

    let has_sensitive_input = page
        .evaluate(
            "(() => Boolean(document.querySelector('input[type=\"password\"], input[autocomplete=\"one-time-code\"]')))()"
                .to_owned(),
        )
        .await
        .ok()
        .is_some_and(|val| {
            val.as_bool() == Some(true)
                || val.as_str().is_some_and(|raw| raw.trim() == "true")
        });

    if is_signin_page_url(&tab.id, &tab.url, has_sensitive_input) {
        return Ok(Some(BotWatchFrame {
            bot_id: bot,
            tab_id: tab.id,
            url: sanitize_watch_url(&tab.url, true),
            title: tab.title,
            is_signin_page: true,
            png_base64: String::new(),
            captured_at,
        }));
    }

    // RAM-only screenshot capture via CDP (never written to disk).
    let shot = page
        .cdp(
            "Page.captureScreenshot",
            json!({ "format": "png", "fromSurface": true }),
        )
        .await?;
    let png_base64 = shot["data"].as_str().unwrap_or("").to_owned();

    Ok(Some(BotWatchFrame {
        bot_id: bot,
        tab_id: tab.id,
        url: tab.url,
        title: tab.title,
        is_signin_page: false,
        png_base64,
        captured_at,
    }))
}

#[tauri::command]
pub async fn bot_browser_take_over(
    webview: Webview,
    app: AppHandle,
    account_id: String,
    bot_id: String,
    paused: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    let account = validate_id(&account_id, "account_id")?;
    let bot = validate_id(&bot_id, "bot_id")?;
    if !paused {
        // Persist any cookies created while the owner had control before resuming the Bot.
        persist_bot_profile_state(&app, &bot).await?;
    }
    set_bot_paused(&app, &account, &bot, paused);
    Ok(())
}

#[cfg(test)]
#[path = "bot_browser_tests.rs"]
mod tests;

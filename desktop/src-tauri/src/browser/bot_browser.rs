//! A Bot's own browser on this computer: its websites, its saved sign-ins, and the owner's hold on it.
//!
//! The pages a job opens are in `bot_pages`. Here is what the owner does: signing in on a page no agent can
//! read (`sign_in_tab`), watching (`watch`), taking the pages over, allowing clicks on a website, and
//! removing a sign-in. Sign-ins are sealed with this computer's key and live in Chromium's memory only.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use misty_cef::bot_network_lock::{
    detect_auth_required, BotBrowseMode, BotNetworkLockRegistry, BotNetworkPolicy, SiteAuthState,
};
use misty_cef::bot_profile::{BotBrowserProfileKind, BotProfileVault, SealedBotCookie};
use misty_cef::cookies::{self, OutsideCookie, SiteCookie};
use misty_cef::CefBrowserManager;
use rand::Rng;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::json;
use misty_core::storage::store::Store;
use tauri::{AppHandle, Emitter, Manager, State, Webview};
use url::Url;

use crate::app::runtime::MistyRuntime;
use crate::browser::bot_pages;
use crate::project::person_window;

mod sign_in_tab;
mod watch;
pub use sign_in_tab::*;
pub use watch::*;

const VAULT_KEY_SERVICE: &str = "com.mistysys.desktop.bot-vault";
const VAULT_KEY_SLOT: &str = "master-key";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BotSiteStatus {
    pub origin: String,
    pub mode: String,
    pub status: String,
    pub click_allowed: bool,
    pub updated_at: i64,
}

static PAUSED_BOTS: LazyLock<Mutex<HashSet<(String, String)>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

static VAULT_KEY_CACHE: LazyLock<Mutex<Option<[u8; 32]>>> = LazyLock::new(|| Mutex::new(None));

/// The Bots whose sealed sign-ins are in Chromium's memory since Misty started.
static LOADED: LazyLock<tokio::sync::Mutex<HashSet<String>>> = LazyLock::new(Default::default);

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn validate_id(raw: &str, label: &str) -> Result<String, String> {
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

pub(crate) fn normalize_origin(raw: &str) -> Result<(String, String), String> {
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
    misty_core::files::paths::misty_home_dir().map_or_else(
        || std::env::temp_dir().join("profiles"),
        |home| misty_core::storage::browser_profiles::open(&home),
    )
}

fn load_or_create_vault_key() -> Result<[u8; 32], String> {
    if let Some(cached) = VAULT_KEY_CACHE.lock().ok().and_then(|slot| *slot) {
        return Ok(cached);
    }
    let key: [u8; 32] = match misty_core::storage::keychain::load(VAULT_KEY_SERVICE, VAULT_KEY_SLOT)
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
            misty_core::storage::keychain::store(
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

pub(crate) fn note_paused(account_id: &str, bot_id: &str, paused: bool) {
    if let Ok(mut set) = PAUSED_BOTS.lock() {
        let key = (account_id.to_owned(), bot_id.to_owned());
        if paused {
            set.insert(key);
        } else {
            set.remove(&key);
        }
    }
}

fn set_bot_paused(app: &AppHandle, account_id: &str, bot_id: &str, paused: bool) {
    note_paused(account_id, bot_id, paused);
    for run_id in crate::engines::runs::live_run_ids_for_bot(account_id, bot_id) {
        crate::agents::run_control::take_over::hold(&run_id, paused);
    }
    if let Some(cef) = CefBrowserManager::global() {
        // Its pages on the open web are in profiles of their own.
        let own = bot_pages::of_bot(account_id, bot_id);
        let profile = my_sites_profile(bot_id);
        for tab in cef.tabs.list() {
            if profile.as_ref() == Ok(&tab.profile_id) || own.contains(&tab.id) {
                let _ = cef.tabs.set_human_in_control(&tab.id, paused);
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
    if !paused {
        // A page the owner kept after its job ended isn't needed anymore.
        let (app, account, bot) = (app.clone(), account_id.to_owned(), bot_id.to_owned());
        tauri::async_runtime::spawn(async move {
            bot_pages::close_ended(&app, &account, &bot).await;
        });
    }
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
        // A job's page keeps the websites it was opened with. Only the clicking changes.
        let mut policy = registry
            .get_policy(&tab.id)
            .unwrap_or_else(|| BotNetworkPolicy::my_sites_look_only(bot_id, allowed_hosts.clone()));
        policy.mode = BotBrowseMode::LookOnly;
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

fn my_sites_profile(bot_id: &str) -> Result<String, String> {
    (BotBrowserProfileKind::MySites {
        bot_id: bot_id.to_owned(),
    })
    .profile_id()
}

/// Runs one cookie job of a Bot's profile on Chromium's thread and waits for its answer.
async fn with_cookies<T: Send + 'static>(
    app: &AppHandle,
    bot_id: &str,
    work: impl FnOnce(&CefBrowserManager, &str, tokio::sync::oneshot::Sender<T>) -> Result<(), String>
        + Send
        + 'static,
) -> Result<T, String> {
    let gone = || "Misty's browser couldn't open the Bot's sign-ins.".to_owned();
    let profile = my_sites_profile(bot_id)?;
    let cef = CefBrowserManager::global()
        .filter(|cef| cef.is_initialized())
        .ok_or_else(gone)?;
    let (answer, answered) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        // A failure drops the sender, which ends the wait.
        let _ = work(&cef, &profile, answer);
    })
    .map_err(|_| gone())?;
    tokio::time::timeout(Duration::from_secs(5), answered)
        .await
        .map_err(|_| gone())?
        .map_err(|_| gone())
}

async fn write_sealed_cookies(app: &AppHandle, bot_id: &str) -> Result<(), String> {
    let (vault_root, bot) = (profiles_root(), bot_id.to_owned());
    let sealed = tokio::task::spawn_blocking(move || {
        let key = load_or_create_vault_key()?;
        BotProfileVault::new(&vault_root)
            .load_state(&BotBrowserProfileKind::MySites { bot_id: bot }, &key)
    })
    .await
    .map_err(|error| format!("Could not open Bot cookie vault: {error}"))??;
    if sealed.cookies.is_empty() {
        return Ok(());
    }
    let found: Vec<SiteCookie> = sealed
        .cookies
        .into_iter()
        .map(OutsideCookie::from)
        .map(SiteCookie::from)
        .collect();
    with_cookies(app, bot_id, move |cef, profile, answer| {
        cookies::write(cef, profile, found, move |count| {
            let _ = answer.send(count);
        })
    })
    .await
    .map(|_| ())
}

/// Puts a Bot's sealed sign-ins into its browser, once after Misty starts.
pub(crate) async fn load_bot_profile(app: &AppHandle, bot_id: &str) -> Result<(), String> {
    let mut loaded = LOADED.lock().await;
    if !loaded.contains(bot_id) {
        write_sealed_cookies(app, bot_id).await?;
        loaded.insert(bot_id.to_owned());
    }
    Ok(())
}

/// Seals the sign-ins the Bot's browser has now.
async fn seal_live_cookies(app: &AppHandle, bot_id: &str) -> Result<(), String> {
    let _changing = LOADED.lock().await;
    let live = with_cookies(app, bot_id, |cef, profile, answer| {
        cookies::read(cef, profile, move |found| {
            let _ = answer.send(found);
        })
    })
    .await?;
    let live: Vec<SealedBotCookie> = live
        .iter()
        .map(|cookie| SealedBotCookie::from(&cookie.to_outside_cookie()))
        .collect();
    let (vault_root, bot) = (profiles_root(), bot_id.to_owned());
    tokio::task::spawn_blocking(move || {
        let key = load_or_create_vault_key()?;
        persist_cookies_to_vault(&BotProfileVault::new(&vault_root), &key, &bot, Some(live))
    })
    .await
    .map_err(|error| format!("Could not save Bot cookie vault: {error}"))?
}

/// Keeps what a Bot's websites changed in its sign-ins. A sign-in the owner is still in the middle of is
/// left out.
pub(crate) async fn keep_bot_profile(app: &AppHandle, bot_id: &str) -> Result<(), String> {
    if sign_in_tab::is_open_for(bot_id) || !LOADED.lock().await.contains(bot_id) {
        return Ok(());
    }
    seal_live_cookies(app, bot_id).await
}

/// Takes the Bot's browser back to its sealed sign-ins.
async fn restore_bot_profile(app: &AppHandle, bot_id: &str) -> Result<(), String> {
    let _changing = LOADED.lock().await;
    with_cookies(app, bot_id, |cef, profile, answer| {
        cookies::remove(
            cef,
            profile,
            |_| true,
            move || {
                let _ = answer.send(());
            },
        )
    })
    .await?;
    write_sealed_cookies(app, bot_id).await
}

/// Notes that a Bot's website waits for its owner to sign in.
pub(crate) async fn mark_needs_you(app: &AppHandle, account_id: &str, bot_id: &str, origin: &str) {
    let Some(store) = app
        .try_state::<MistyRuntime>()
        .map(|runtime| runtime.environment.store())
    else {
        return;
    };
    let (account, bot, origin) = (account_id.to_owned(), bot_id.to_owned(), origin.to_owned());
    let noted = tokio::task::spawn_blocking(move || {
        upsert_site_status(&store, &account, &bot, &origin, "my_sites", "needs_you")
    })
    .await;
    if let Ok(Err(error)) = noted {
        eprintln!("A Bot's website couldn't be marked: {error}");
    }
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
    if CefBrowserManager::global().is_some_and(|cef| cef.is_initialized()) {
        let host_for_cef = host.clone();
        with_cookies(&app, &bot, move |cef, profile, answer| {
            cookies::remove(
                cef,
                profile,
                move |domain| domain_matches_host(domain, &host_for_cef),
                move || {
                    let _ = answer.send(());
                },
            )
        })
        .await?;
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
    if paused {
        set_bot_paused(&app, &account, &bot, true);
        return Ok(());
    }
    // An open sign-in page keeps the Bot waiting until it is finished.
    if sign_in_tab::is_open_for(&bot) {
        return Ok(());
    }
    // Keeps what the owner changed. The Bot goes on even when that fails.
    let kept = keep_bot_profile(&app, &bot).await;
    set_bot_paused(&app, &account, &bot, false);
    kept
}

#[cfg(test)]
#[path = "bot_browser_tests.rs"]
mod tests;

//! The page the owner signs in on, inside a Bot's own browser.
//!
//! No agent can read it, and the Bot's pages wait while it is open. The sign-in is kept only when the
//! owner presses Done. Closed in any other way, the Bot's sign-ins go back to what they were.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use misty_cef::bot_profile::BotBrowserProfileKind;
use misty_cef::tab::{TabBounds, TabCreateSpec};
use misty_cef::CefBrowserManager;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State, Webview};

use super::{
    is_bot_paused, keep_bot_profile, load_bot_profile, normalize_origin, restore_bot_profile,
    seal_live_cookies, set_bot_paused, upsert_site_status, validate_id,
};
use crate::app::runtime::MistyRuntime;
use crate::browser::{cef_bridge, PARKED_POSITION};
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenSignInResult {
    pub tab_id: String,
}

#[derive(Clone, Debug)]
pub(super) struct SignInTab {
    pub account: String,
    pub bot: String,
    pub origin: String,
    /// The Bot was already stopped or taken over before, and stays so afterwards.
    pub was_paused: bool,
}

static TABS: LazyLock<Mutex<HashMap<String, SignInTab>>> = LazyLock::new(Mutex::default);

fn tabs() -> MutexGuard<'static, HashMap<String, SignInTab>> {
    TABS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn is_signin_tab(tab_id: &str) -> bool {
    tabs().contains_key(tab_id)
}

pub(super) fn is_open_for(bot_id: &str) -> bool {
    tabs().values().any(|tab| tab.bot == bot_id)
}

pub(super) fn note(tab_id: &str, tab: SignInTab) {
    tabs().insert(tab_id.to_owned(), tab);
}

/// The sign-in page with this id, if it is this Bot's.
pub(super) fn owned(tab_id: &str, account: &str, bot: &str) -> Option<SignInTab> {
    tabs()
        .get(tab_id)
        .filter(|tab| tab.account == account && tab.bot == bot)
        .cloned()
}

pub(super) fn take(tab_id: &str) -> Option<SignInTab> {
    tabs().remove(tab_id)
}

/// A sign-in page closed without Done or Skip, such as with its window.
pub(crate) fn signin_tab_closed(app: &AppHandle, tab_id: &str) {
    let Some(tab) = take(tab_id) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        forget_unfinished(&app, &tab).await;
        set_bot_paused(&app, &tab.account, &tab.bot, tab.was_paused);
    });
}

/// A window the sign-in asks for opens in the same page, never among the owner's own tabs.
pub(crate) fn signin_follows(app: &AppHandle, tab_id: &str, address: &str) {
    let web = url::Url::parse(address)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"));
    if let Some(url) = web {
        let (app, tab_id) = (app.clone(), tab_id.to_owned());
        tauri::async_runtime::spawn(async move {
            let _ = cef_bridge::navigate_tab(&app, tab_id, url.to_string()).await;
        });
    }
}

async fn forget_unfinished(app: &AppHandle, tab: &SignInTab) {
    if let Err(error) = restore_bot_profile(app, &tab.bot).await {
        eprintln!("An unfinished sign-in couldn't be undone: {error}");
    }
}

/// Closes a sign-in page this Bot still has open. Answers whether the Bot was paused before that one.
async fn replace_earlier(app: &AppHandle, account: &str, bot: &str) -> bool {
    let earlier: Vec<(String, SignInTab)> = {
        let mut tabs = tabs();
        let ids: Vec<String> = tabs
            .iter()
            .filter(|(_, tab)| tab.bot == bot)
            .map(|(id, _)| id.clone())
            .collect();
        ids.into_iter()
            .filter_map(|id| tabs.remove(&id).map(|tab| (id, tab)))
            .collect()
    };
    let Some((_, first)) = earlier.first().cloned() else {
        return is_bot_paused(account, bot);
    };
    for (id, _) in earlier {
        cef_bridge::close_tab(app, id);
    }
    forget_unfinished(app, &first).await;
    first.was_paused
}

#[tauri::command]
pub async fn bot_browser_open_signin(
    webview: Webview,
    app: AppHandle,
    account_id: String,
    bot_id: String,
    origin: String,
) -> Result<OpenSignInResult, String> {
    person_window(&webview)?;
    let account = validate_id(&account_id, "account_id")?;
    let bot = validate_id(&bot_id, "bot_id")?;
    let (origin, _host) = normalize_origin(&origin)?;
    let profile_id = (BotBrowserProfileKind::MySites {
        bot_id: bot.clone(),
    })
    .profile_id()?;
    if !CefBrowserManager::global().is_some_and(|chromium| chromium.is_initialized()) {
        return Err("Misty's browser isn't available on this computer.".to_owned());
    }

    let was_paused = replace_earlier(&app, &account, &bot).await;
    set_bot_paused(&app, &account, &bot, true);
    let opened = async {
        load_bot_profile(&app, &bot).await?;
        // What the Bot's pages have now is what an unfinished sign-in goes back to.
        keep_bot_profile(&app, &bot).await?;
        let tab_id = format!("bot-signin-{}", uuid::Uuid::new_v4().simple());
        note(
            &tab_id,
            SignInTab {
                account: account.clone(),
                bot: bot.clone(),
                origin: origin.clone(),
                was_paused,
            },
        );
        // Parked until the screen beside the chat places it.
        let spec = TabCreateSpec {
            id: tab_id.clone(),
            url: origin.clone(),
            profile_id,
            bounds: TabBounds {
                x: PARKED_POSITION.x,
                y: PARKED_POSITION.y,
                width: 1024.0,
                height: 768.0,
            },
            scope_id: format!("bot-signin:{bot}"),
            headless: true,
            is_agent_tab: false,
            start_script: String::new(),
        };
        match cef_bridge::create_tab(&app, webview.window(), spec).await {
            Ok(true) => Ok(tab_id),
            made => {
                take(&tab_id);
                Err(made
                    .err()
                    .unwrap_or_else(|| "The sign-in page couldn't be opened.".to_owned()))
            }
        }
    }
    .await;
    if opened.is_err() {
        set_bot_paused(&app, &account, &bot, was_paused);
    }
    opened.map(|tab_id| OpenSignInResult { tab_id })
}

/// Ends a sign-in. Done keeps it. Otherwise the Bot's sign-ins stay as they were.
#[tauri::command]
pub async fn bot_browser_finish_signin(
    webview: Webview,
    app: AppHandle,
    runtime: State<'_, MistyRuntime>,
    account_id: String,
    bot_id: String,
    tab_id: String,
    done: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    let account = validate_id(&account_id, "account_id")?;
    let bot = validate_id(&bot_id, "bot_id")?;
    let Some(tab) = owned(&tab_id, &account, &bot) else {
        return if done {
            Err("The sign-in page was closed. Open it again to sign in.".to_owned())
        } else {
            Ok(())
        };
    };
    if done {
        // The page stays open when this fails, so Done can be pressed again.
        seal_live_cookies(&app, &bot).await?;
        let store = runtime.environment.store();
        let (origin, for_store) = (tab.origin.clone(), bot.clone());
        tokio::task::spawn_blocking(move || {
            upsert_site_status(
                &store,
                &account,
                &for_store,
                &origin,
                "my_sites",
                "signed_in",
            )
        })
        .await
        .map_err(|error| format!("Failed to update Bot site status: {error}"))??;
        if let (Some(chromium), Ok((_, host))) =
            (CefBrowserManager::global(), normalize_origin(&tab.origin))
        {
            chromium.bot_network_lock.clear_auth_state(&bot, &host);
        }
    }
    // Closing by itself meanwhile has cleaned up already.
    if take(&tab_id).is_none() {
        return Ok(());
    }
    cef_bridge::close_tab(&app, tab_id);
    if !done {
        forget_unfinished(&app, &tab).await;
    }
    set_bot_paused(&app, &tab.account, &tab.bot, tab.was_paused);
    Ok(())
}

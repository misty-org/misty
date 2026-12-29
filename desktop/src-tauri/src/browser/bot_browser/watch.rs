//! What the owner sees of a Bot's page while watching. The picture stays in memory, and a sign-in page is
//! never pictured.

use misty_cef::bot_profile::BotBrowserProfileKind;
use misty_cef::tab::TabSnapshot;
use misty_cef::CefBrowserManager;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Webview};

use super::{is_signin_page_url, now_secs, sanitize_watch_url, validate_id};
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::bot_pages;
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BotWatchFrame {
    pub bot_id: String,
    pub tab_id: String,
    pub url: String,
    pub title: String,
    pub is_signin_page: bool,
    pub png_base64: String,
    pub captured_at: i64,
}

/// The page to show: the one the Bot used last, then any other page of its own, and the owner's sign-in
/// page only when there is no other.
pub(super) fn page_to_watch(
    recent: &[String],
    tabs: &[TabSnapshot],
    profile_id: &str,
) -> Option<TabSnapshot> {
    let own = |agent: bool| {
        tabs.iter()
            .find(|tab| tab.profile_id == profile_id && tab.is_agent_tab == agent)
    };
    recent
        .iter()
        .find_map(|id| tabs.iter().find(|tab| tab.id == *id))
        .or_else(|| own(true))
        .or_else(|| own(false))
        .cloned()
}

fn frame(bot: &str, tab: &TabSnapshot, picture: Option<String>) -> BotWatchFrame {
    BotWatchFrame {
        bot_id: bot.to_owned(),
        tab_id: tab.id.clone(),
        url: sanitize_watch_url(&tab.url, picture.is_none()),
        title: tab.title.clone(),
        is_signin_page: picture.is_none(),
        png_base64: picture.unwrap_or_default(),
        captured_at: now_secs(),
    }
}

/// `None` when the Bot has no page open. An error leaves what was shown before.
#[tauri::command]
pub async fn bot_browser_watch_frame(
    webview: Webview,
    app: AppHandle,
    account_id: String,
    bot_id: String,
) -> Result<Option<BotWatchFrame>, String> {
    person_window(&webview)?;
    let account = validate_id(&account_id, "account_id")?;
    let bot = validate_id(&bot_id, "bot_id")?;
    let Some(chromium) = CefBrowserManager::global() else {
        return Ok(None);
    };
    let profile_id = (BotBrowserProfileKind::MySites {
        bot_id: bot.clone(),
    })
    .profile_id()?;
    let recent = bot_pages::of_bot(&account, &bot);
    let Some(tab) = page_to_watch(&recent, &chromium.tabs.list(), &profile_id) else {
        return Ok(None);
    };
    if is_signin_page_url(&tab.id, &tab.url, false) {
        return Ok(Some(frame(&bot, &tab, None)));
    }
    let page = AgentPage::open(&app, &tab.id)?;
    if bot_pages::shows_secret_field(&page).await? {
        return Ok(Some(frame(&bot, &tab, None)));
    }
    let shot = page
        .cdp(
            "Page.captureScreenshot",
            json!({ "format": "png", "fromSurface": true }),
        )
        .await?;
    // The page may have moved on to a sign-in while it was pictured.
    let now = chromium.tabs.get(&tab.id).ok_or("The page was closed.")?;
    if is_signin_page_url(&now.id, &now.url, false) || bot_pages::shows_secret_field(&page).await? {
        return Ok(Some(frame(&bot, &now, None)));
    }
    let picture = shot["data"]
        .as_str()
        .filter(|picture| !picture.is_empty())
        .ok_or("The page gave no picture.")?;
    Ok(Some(frame(&bot, &now, Some(picture.to_owned()))))
}

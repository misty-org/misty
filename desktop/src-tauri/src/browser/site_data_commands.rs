//! What the Browser's sidebar asks of Chromium about sites: their permissions, their stored data,
//! and the person's own browsing data. Only a person's window may ask.

use crate::browser::signins::{agents_profile, site_of, valid};
use misty_cef::cookies;
use misty_cef::site_data::{self, Answer};
use misty_cef::CefBrowserManager;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{AppHandle, Manager, Webview};

const CLOSED: &str = "This page is closed.";

fn chromium() -> Result<Arc<CefBrowserManager>, String> {
    CefBrowserManager::global()
        .filter(|chromium| chromium.is_initialized())
        .ok_or_else(|| "The Browser is unavailable.".to_owned())
}

/// Runs `work` on Chromium's thread and waits for what it hands to `done`.
pub(super) async fn ask<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(Arc<CefBrowserManager>, Box<dyn FnOnce(T) + Send>) -> Result<(), String>
        + Send
        + 'static,
) -> Result<T, String> {
    let chromium = chromium()?;
    let (send, receive) = tokio::sync::oneshot::channel();
    let send = Arc::new(std::sync::Mutex::new(Some(send)));
    let failed = send.clone();
    app.run_on_main_thread(move || {
        let done = Box::new(move |answer| {
            if let Some(send) = send.lock().ok().and_then(|mut send| send.take()) {
                let _ = send.send(Ok(answer));
            }
        });
        if let Err(error) = work(chromium, done) {
            if let Some(send) = failed.lock().ok().and_then(|mut send| send.take()) {
                let _ = send.send(Err(error));
            }
        }
    })
    .map_err(|error| error.to_string())?;
    tokio::time::timeout(std::time::Duration::from_secs(15), receive)
        .await
        .map_err(|_| "The Browser didn't answer.".to_owned())?
        .map_err(|_| "The Browser didn't answer.".to_owned())?
}

/// The address of a person's own open page. An agent's page is never theirs to change here.
fn page_of(tab_id: &str) -> Result<(url::Url, String), String> {
    let tab = chromium()?
        .tabs
        .get(tab_id)
        .filter(|tab| !tab.is_agent_tab)
        .ok_or(CLOSED)?;
    let url = url::Url::parse(&tab.url)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .ok_or("This page has no site settings.")?;
    Ok((url, tab.profile_id))
}

#[tauri::command]
pub async fn browser_permission_answer(
    caller: Webview,
    app: AppHandle,
    ask_id: String,
    answer: String,
) -> Result<(), String> {
    crate::project::person_window(&caller)?;
    let answer = match answer.as_str() {
        "allow" => Answer::Allow,
        "block" => Answer::Block,
        "dismiss" => Answer::Dismiss,
        _ => return Err("Choose Allow or Block.".to_owned()),
    };
    ask(&app, move |_, done| {
        // One that already ended has nothing left to answer.
        site_data::answer_on_ui_thread(&ask_id, answer);
        done(());
        Ok(())
    })
    .await
}

#[derive(Debug, Serialize)]
pub struct SiteSetting {
    name: &'static str,
    value: &'static str,
}

#[tauri::command]
pub async fn browser_site_settings(
    caller: Webview,
    app: AppHandle,
    tab_id: String,
) -> Result<Vec<SiteSetting>, String> {
    crate::project::person_window(&caller)?;
    let origin = page_of(&tab_id)?.0.origin().ascii_serialization();
    ask(&app, move |_, done| {
        let settings = site_data::site_settings_on_ui_thread(&tab_id, &origin).ok_or(CLOSED)?;
        done(
            settings
                .into_iter()
                .map(|(name, value)| SiteSetting { name, value })
                .collect(),
        );
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn browser_site_setting_set(
    caller: Webview,
    app: AppHandle,
    tab_id: String,
    origin: String,
    name: String,
    value: String,
) -> Result<(), String> {
    crate::project::person_window(&caller)?;
    let current = page_of(&tab_id)?.0.origin().ascii_serialization();
    // The page may have gone to another site while the settings were open.
    if current != origin {
        return Err("This page moved to another site.".to_owned());
    }
    ask(&app, move |_, done| {
        site_data::set_site_setting_on_ui_thread(&tab_id, &origin, &name, &value)?;
        done(());
        Ok(())
    })
    .await
}

/// Forgets what one site stored: its cookies, and everything else it kept on this computer.
#[tauri::command]
pub async fn browser_site_data_clear(
    caller: Webview,
    app: AppHandle,
    tab_id: String,
    origin: String,
) -> Result<(), String> {
    crate::project::person_window(&caller)?;
    let (url, profile) = page_of(&tab_id)?;
    if url.origin().ascii_serialization() != origin {
        return Err("This page moved to another site.".to_owned());
    }
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let site = site_of(&host);
    ask(&app, move |chromium, done| {
        let picks = move |domain: &str| {
            let domain = domain.trim_start_matches('.').to_ascii_lowercase();
            domain == host || (site.is_some() && site_of(&domain) == site)
        };
        cookies::remove(&chromium, &profile, picks, move || done(()))
    })
    .await?;
    let answer = ask(&app, move |_, done| {
        done(
            misty_cef::live::send_cdp_on_ui_thread(
                &tab_id,
                None,
                "Storage.clearDataForOrigin",
                &serde_json::json!({ "origin": origin, "storageTypes": "all" }),
            )
            .ok_or(CLOSED)?,
        );
        Ok(())
    })
    .await?;
    tokio::time::timeout(std::time::Duration::from_secs(15), answer)
        .await
        .map_err(|_| "The site's data couldn't be cleared.")?
        .map_err(|_| CLOSED.to_owned())?
        .map(|_| ())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowsingData {
    Cookies,
    Cache,
    History,
    Downloads,
}

/// Clears one person's browsing data. Downloaded files stay where they are.
#[tauri::command]
pub async fn browser_data_clear(
    caller: Webview,
    app: AppHandle,
    store: String,
    kinds: Vec<BrowsingData>,
) -> Result<(), String> {
    crate::project::person_window(&caller)?;
    let store = valid(&store)?.to_owned();
    if kinds.contains(&BrowsingData::Cookies) {
        let mut profiles = vec![store.clone()];
        // Agents may hold a copy of a sign-in the person let them use.
        let agents = agents_profile(Some(&store));
        if chromium()?.profiles.get(&agents).is_some() {
            profiles.push(agents);
        }
        for profile in profiles {
            ask(&app, move |chromium, done| {
                cookies::remove(&chromium, &profile, |_| true, move || done(()))
            })
            .await?;
        }
    }
    if kinds.contains(&BrowsingData::Cache) {
        let profile = store.clone();
        ask(&app, move |chromium, done| {
            site_data::clear_cache_on_ui_thread(&chromium, &profile, move || done(()))
        })
        .await?;
    }
    if kinds.contains(&BrowsingData::History) {
        crate::browser::web_history::clear(&store)?;
    }
    if kinds.contains(&BrowsingData::Downloads) {
        chromium()?
            .downloads
            .forget(|record| record.profile_id == store);
    }
    Ok(())
}

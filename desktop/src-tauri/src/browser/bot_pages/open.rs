//! Opening a page for a Bot's job, and searching the web.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use misty_agents::tools::PageStep;
use misty_cef::bot_network_lock::{
    BotBlockCategory, BotNetworkDecision, BotNetworkPolicy, BotRequestContext, BotResourceKind,
    RequestBodyState,
};
use misty_cef::bot_profile::BotBrowserProfileKind;
use misty_cef::tab::{TabBounds, TabCreateSpec};
use misty_cef::CefBrowserManager;
use misty_core::files::fs;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tokio::time::Instant;
use url::Url;

use super::{
    about, blocked, check, links, pages, sign_in, site_of, tick, BotPage, Step, CLOSED, ENDED,
};
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::agent_pages::page_agent::call;
use crate::browser::{app_windows, bot_browser, cef_bridge, PARKED_POSITION};

const MOST_PAGES: usize = 8;
const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 800.0;
/// Reads well without scripts, and signed out.
const SEARCH: &str = "https://html.duckduckgo.com/html/";
const MOST_QUERY: usize = 400;
pub(in crate::browser) const NO_BROWSER: &str = "Misty's browser isn't available on this computer.";
pub(in crate::browser) const NOT_OPENED: &str = "That page didn't open. The website may be unreachable, or it sent the browser on to an address this Bot may not open.";

const RESULTS: &str = r#"
const text = (el) => (el?.innerText ?? el?.textContent ?? "").replace(/\s+/g, " ").trim();
const found = [];
for (const link of document.querySelectorAll("a.result__a[href]")) {
    const box = link.closest(".result");
    if (box?.classList.contains("result--ad")) continue;
    found.push({ title: text(link).slice(0, 200), url: link.href, snippet: text(box?.querySelector(".result__snippet")).slice(0, 400) });
    if (found.length === 20) break;
}
return JSON.stringify(found);
"#;

/// How an address was taken by the page it was opened in.
pub(in crate::browser) enum Landed {
    Page,
    /// It shows, and something on it is still loading.
    Loading,
    /// It was a file, which is saved instead of shown.
    File(String),
}

pub(in crate::browser) fn web_address(raw: &str) -> Result<Url, String> {
    let raw = raw.trim();
    let whole = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    Url::parse(&whole)
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
        })
        .ok_or_else(|| "Give a full web address, such as https://example.com/page.".to_owned())
}

pub(super) async fn open(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let url = web_address(step.text("url"))?;
    let open_web = on_open_web(step, &url)?;
    if let Some(why) = blocked(&url) {
        return Err(why);
    }
    if open_web && !links::may_open(&step.job(), &url) {
        return Err("On the open web you can open only what you have seen: a search result, or a link on a page this job opened. Use browser_search to find it first.".to_owned());
    }
    let (tab, fresh) = if step.text("tabId").is_empty() {
        let fresh = make(app, step, &url, open_web, false).await?;
        (fresh.tab.clone(), Some(fresh))
    } else {
        let (tab, page) = super::page_of(step)?;
        if page.open_web != open_web {
            return Err("That page belongs to the other browser: a Bot's own websites are signed in, the open web is signed out. Leave out tabId.".to_owned());
        }
        (tab, None)
    };
    let answer = show(app, step, &tab, &url, fresh.is_some()).await?;
    if let Some(fresh) = fresh {
        fresh.keep();
    }
    Ok(answer)
}

/// Goes back, forward, or to the same address again. It opens the address anew, so a page from before is never shown
/// under rules that were made for another one.
pub(super) async fn again(app: &AppHandle, step: &Step, action: PageStep) -> Result<Value, String> {
    let (tab, page) = super::page_of(step)?;
    let view = AgentPage::open(app, &tab).map_err(|_| CLOSED.to_owned())?;
    let mut url = match action {
        PageStep::Back => view.in_history(-1).await?.1,
        PageStep::Forward => view.in_history(1).await?.1,
        _ => view.url().map_err(|_| CLOSED.to_owned())?,
    };
    if let Some(why) = blocked(&url) {
        return Err(why);
    }
    if page.open_web && !links::may_open(&step.job(), &url) {
        return Err("This job hasn't seen that page, so it can't go there.".to_owned());
    }
    if !page.open_web && super::site_of(&step.sites, &url).is_none() {
        return Err("That page isn't on one of this Bot's websites.".to_owned());
    }
    url.set_fragment(None);
    show(app, step, &tab, &url, false).await
}

pub(super) async fn search(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let query = search_words(&step.arguments)?;
    if !step.open_web {
        return Err("This Bot may open only its own websites, so it can't search the web. Its owner can change that.".to_owned());
    }
    let url = search_address(&query)?;
    let job = step.job();
    let earlier = pages()
        .open
        .iter()
        .find(|(_, page)| page.searches && page.job == job && page.account == step.account)
        .map(|(tab, _)| tab.clone());
    let (tab, fresh) = match earlier {
        Some(tab) => (tab, None),
        None => {
            let fresh = make(app, step, &url, true, true).await?;
            (fresh.tab.clone(), Some(fresh))
        }
    };
    let mut answer = show(app, step, &tab, &url, fresh.is_some()).await?;
    if let Some(fresh) = fresh {
        fresh.keep();
    }
    if answer["needsSignIn"] == true {
        return Ok(answer);
    }
    let view = AgentPage::open(app, &tab).map_err(|_| CLOSED.to_owned())?;
    let results = results_on(&view).await?;
    links::note(
        &job,
        results.iter().filter_map(|result| result["url"].as_str()),
    );
    let more = found_on(&view, &query, results).await?;
    if let (Some(answer), Value::Object(more)) = (answer.as_object_mut(), more) {
        answer.extend(more);
    }
    Ok(answer)
}

/// Where a search is shown.
pub(in crate::browser) fn search_address(query: &str) -> Result<Url, String> {
    Url::parse_with_params(SEARCH, [("q", query)])
        .map_err(|_| "That can't be searched for.".to_owned())
}

pub(in crate::browser) fn search_words(arguments: &Value) -> Result<String, String> {
    let words = arguments["query"].as_str().unwrap_or("").trim();
    let query: String = words.chars().take(MOST_QUERY).collect();
    if query.is_empty() {
        return Err("Say what to search for.".to_owned());
    }
    Ok(query)
}

/// The results a search page shows, each with the address it really leads to.
pub(in crate::browser) async fn results_on(view: &AgentPage) -> Result<Vec<Value>, String> {
    let found = view.beside(None, RESULTS.to_owned()).await?;
    let mut results: Vec<Value> = serde_json::from_str(&found).unwrap_or_default();
    for result in &mut results {
        let shown = result["url"].as_str().and_then(|url| Url::parse(url).ok());
        if let Some(target) = shown.as_ref().and_then(links::behind) {
            result["url"] = json!(target.to_string());
        }
    }
    Ok(results)
}

/// What a search answers with, besides the page's own fields.
pub(in crate::browser) async fn found_on(
    view: &AgentPage,
    query: &str,
    results: Vec<Value>,
) -> Result<Value, String> {
    let mut more = json!({ "query": query });
    if results.is_empty() {
        let text = super::read::text_of(view, "").await.unwrap_or_default();
        let trimmed: String = text["text"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(4_000)
            .collect();
        more["text"] = json!(trimmed);
        more["message"] = json!("No results were found on the page. Its text is given instead.");
    }
    more["results"] = json!(results);
    Ok(more)
}

/// Which of the Bot's two browsers an address opens in: its own websites, signed in, or the open web.
pub(super) fn on_open_web(step: &Step, url: &Url) -> Result<bool, String> {
    let own = site_of(&step.sites, url).is_some();
    let host = url.host_str().unwrap_or("That address");
    match step.text("mode") {
        "" | "my_sites" if own => Ok(false),
        "" | "open_web" if step.open_web => Ok(true),
        "" => Err(format!(
            "{host} isn't one of this Bot's websites, and this Bot may not open others."
        )),
        "my_sites" => Err(format!("{host} isn't one of this Bot's websites.")),
        "open_web" => Err("This Bot may open only its own websites.".to_owned()),
        other => Err(format!("mode is my_sites or open_web, not “{other}”.")),
    }
}

/// What the page may load. Look only, except on the websites where the owner allowed clicking.
pub(super) fn policy(step: &Step, open_web: bool, url: &Url) -> BotNetworkPolicy {
    if open_web {
        let mut policy = BotNetworkPolicy::open_web_look_only(&step.job_id);
        for address in links::spellings(url) {
            policy.record_seen_link(&address);
        }
        return policy;
    }
    let hosts = |clicks_only: bool| -> Vec<String> {
        step.sites
            .iter()
            .filter(|site| site.click_allowed || !clicks_only)
            .filter_map(|site| bot_browser::normalize_origin(&site.origin).ok())
            .map(|(_, host)| host)
            .collect()
    };
    let policy = BotNetworkPolicy::my_sites_look_only(&step.bot_id, hosts(false));
    let clicks = hosts(true);
    if clicks.is_empty() {
        policy
    } else {
        policy.with_per_site_click(clicks, Vec::new())
    }
}

/// Asks the policy before Chromium does, so the agent hears why an address can't be opened.
async fn allowed(
    chromium: &CefBrowserManager,
    policy: BotNetworkPolicy,
    url: &Url,
) -> Result<(), String> {
    let (guard, address) = (chromium.network_guard.clone(), url.to_string());
    let decision = tauri::async_runtime::spawn_blocking(move || {
        policy.evaluate(
            &guard,
            &BotRequestContext {
                url: address,
                method: "GET".to_owned(),
                is_navigation: true,
                is_main_frame: true,
                is_form_submission: false,
                resource_kind: BotResourceKind::MainFrame,
                body: RequestBodyState::Empty,
                initiator_known: true,
            },
        )
    })
    .await
    .map_err(|error| error.to_string())?;
    match decision {
        BotNetworkDecision::Allow => Ok(()),
        BotNetworkDecision::Block {
            category: BotBlockCategory::GetFormOrDangerousAction,
            ..
        } => Err(
            "Opening that address would do something, not only show something, so a Bot can't open it."
                .to_owned(),
        ),
        BotNetworkDecision::Block { reason, .. } => Err(reason),
    }
}

fn profile(step: &Step, open_web: bool) -> Result<String, String> {
    let kind = if open_web {
        BotBrowserProfileKind::OpenWeb {
            run_id: short(&step.job_id),
        }
    } else {
        BotBrowserProfileKind::MySites {
            bot_id: step.bot_id.clone(),
        }
    };
    kind.profile_id()
}

/// A profile's name has room for 44 characters.
pub(super) fn short(id: &str) -> String {
    let fits = id.len() <= 44
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    if fits {
        id.to_owned()
    } else {
        hex::encode(Sha256::digest(id.as_bytes()))[..32].to_owned()
    }
}

/// A new page nobody has heard of yet. It closes again unless it is kept: when it didn't open, or when
/// nobody waits for the answer any more. It stays when the owner has just taken it.
struct Fresh<'a> {
    app: &'a AppHandle,
    step: &'a Step,
    tab: String,
    kept: bool,
}

impl Fresh<'_> {
    fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for Fresh<'_> {
    fn drop(&mut self) {
        if self.kept || bot_browser::is_bot_paused(&self.step.account, &self.step.bot_id) {
            return;
        }
        super::closed(&self.tab);
        cef_bridge::close_tab(self.app, self.tab.clone());
    }
}

/// Makes a parked page. What it may load is settled before Chromium asks for anything.
async fn make<'a>(
    app: &'a AppHandle,
    step: &'a Step,
    url: &Url,
    open_web: bool,
    searches: bool,
) -> Result<Fresh<'a>, String> {
    let chromium = CefBrowserManager::global()
        .filter(|chromium| chromium.is_initialized())
        .ok_or(NO_BROWSER)?;
    let window = app_windows::primary(app)
        .ok_or("Misty has no window on this computer, so it can't open pages. Its owner has to open Misty first.")?;
    let job = step.job();
    {
        let mut pages = pages();
        let open = pages.open.values().filter(|page| page.job == job).count();
        if open >= MOST_PAGES {
            return Err(format!(
                "This job has {MOST_PAGES} pages open. Close one with browser_close first."
            ));
        }
        pages.jobs.entry(job.clone()).or_default();
    }
    let policy = policy(step, open_web, url);
    allowed(&chromium, policy.clone(), url).await?;
    if !open_web {
        bot_browser::load_bot_profile(app, &step.bot_id).await?;
    }
    let job_folder = step.folder.clone();
    let downloads =
        tauri::async_runtime::spawn_blocking(move || own_folder(&job_folder, "downloads"))
            .await
            .map_err(|error| error.to_string())??;
    let tab = format!("bot-page-{}", uuid::Uuid::new_v4().simple());
    let spec = TabCreateSpec {
        id: tab.clone(),
        url: url.to_string(),
        profile_id: profile(step, open_web)?,
        bounds: TabBounds {
            x: PARKED_POSITION.x,
            y: PARKED_POSITION.y,
            width: WIDTH,
            height: HEIGHT,
        },
        scope_id: format!("bot:{}:{}", step.bot_id, step.job_id),
        headless: true,
        is_agent_tab: true,
        start_script: String::new(),
    };
    forget_sign_in_state(&chromium, step, open_web, url);
    chromium.bot_network_lock.register_tab(&tab, policy);
    pages().open.insert(
        tab.clone(),
        BotPage {
            account: step.account.clone(),
            job: job.clone(),
            site: own_site(step, open_web, url),
            open_web,
            searches,
            window: window.label().to_owned(),
            shown: false,
            used: tick(),
            clicked: None,
        },
    );
    let fresh = Fresh {
        app,
        step,
        tab: tab.clone(),
        kept: false,
    };
    let made = cef_bridge::create_tab_saving(app, window, spec, downloads).await;
    if !matches!(made, Ok(true)) {
        chromium.bot_network_lock.unregister_tab(&tab);
        return Err(made.err().unwrap_or_else(|| NO_BROWSER.to_owned()));
    }
    if !pages().jobs.contains_key(&job) {
        return Err(ENDED.to_owned());
    }
    if bot_browser::is_bot_paused(&step.account, &step.bot_id) {
        let _ = chromium.tabs.set_human_in_control(&tab, true);
    }
    Ok(fresh)
}

fn own_site(step: &Step, open_web: bool, url: &Url) -> String {
    if open_web {
        String::new()
    } else {
        site_of(&step.sites, url).unwrap_or_default()
    }
}

/// Brings an address up in a page, waits for it, and says what is there.
async fn show(
    app: &AppHandle,
    step: &Step,
    tab: &str,
    url: &Url,
    fresh: bool,
) -> Result<Value, String> {
    let view = AgentPage::open(app, tab).map_err(|_| CLOSED.to_owned())?;
    let landed = if fresh {
        landed(&view, None).await
    } else {
        go(step, &view, url).await
    };
    let page = pages().open.get(tab).cloned().ok_or(CLOSED)?;
    let landed = match landed {
        // The website sent the Bot to a sign-in page elsewhere, which its pages can't load.
        Err(why) if why == NOT_OPENED && sent_to_sign_in(step, &page) => {
            return Ok(sign_in::answer(app, step, &view, &page, url).await);
        }
        landed => landed?,
    };
    if let Landed::File(name) = landed {
        let mut answer = about(&view);
        answer["file"] = json!(name);
        answer["message"] = json!(
            "That address is a file. It is saved in this job's folder; browser_downloads_list says where, and when it is complete."
        );
        return Ok(answer);
    }
    match check(app, step, &view, &page).await {
        Ok(None) => {}
        Ok(Some(answer)) => return Ok(answer),
        Err(why) if why == sign_in::STILL_LOADING => {
            return Ok(json!({
                "tabId": tab,
                "url": sign_in::clean(url).to_string(),
                "title": "",
                "loading": true,
                "message": why,
            }));
        }
        Err(why) => return Err(why),
    }
    links::remember(step, &view).await;
    let mut answer = about(&view);
    if matches!(landed, Landed::Loading) {
        answer["loading"] = json!(true);
    }
    Ok(answer)
}

fn sent_to_sign_in(step: &Step, page: &BotPage) -> bool {
    let site = bot_browser::normalize_origin(&page.site);
    CefBrowserManager::global()
        .zip(site.ok())
        .is_some_and(|(chromium, (_, host))| {
            chromium.bot_network_lock.asks_sign_in(&step.bot_id, &host)
        })
}

/// Whether the website asks for a sign-in is found out anew each time it is opened.
fn forget_sign_in_state(chromium: &CefBrowserManager, step: &Step, open_web: bool, url: &Url) {
    if let (false, Some(host)) = (open_web, url.host_str()) {
        chromium
            .bot_network_lock
            .clear_auth_state(&step.bot_id, host);
    }
}

/// Sends an open page to another address, under what that address allows.
async fn go(step: &Step, view: &AgentPage, url: &Url) -> Result<Landed, String> {
    let chromium = CefBrowserManager::global().ok_or(NO_BROWSER)?;
    let page = pages().open.get(view.id()).cloned().ok_or(CLOSED)?;
    let policy = policy(step, page.open_web, url);
    allowed(&chromium, policy.clone(), url).await?;
    super::refuse_while_taken(step)?;
    forget_sign_in_state(&chromium, step, page.open_web, url);
    chromium.bot_network_lock.register_tab(view.id(), policy);
    if let Some(page) = pages().open.get_mut(view.id()) {
        page.site = own_site(step, page.open_web, url);
        page.searches &= links::is_search_engine(url);
        page.clicked = None;
    }
    sent_to(view, url).await
}

/// Sends a page to an address and waits for what comes. The caller has settled that it may go there.
pub(in crate::browser) async fn sent_to(view: &AgentPage, url: &Url) -> Result<Landed, String> {
    let before = view.url().map_err(|_| CLOSED.to_owned())?;
    let mark = uuid::Uuid::new_v4().to_string();
    let marked = call(view, "mark", json!({ "token": mark })).await.is_ok();
    view.navigate(url);
    let within_page = url.fragment().is_some()
        && links::without_fragment(url) == links::without_fragment(&before);
    if within_page {
        tokio::time::sleep(Duration::from_millis(400)).await;
        return Ok(Landed::Page);
    }
    if !marked {
        // Without a mark, the old document could be taken for the new one.
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    landed(view, marked.then_some(mark.as_str())).await
}

/// Waits for the document that was asked for. `before` is the mark on the one it takes the place of.
pub(in crate::browser) async fn landed(
    view: &AgentPage,
    before: Option<&str>,
) -> Result<Landed, String> {
    let (started, begun) = (Instant::now(), Utc::now());
    loop {
        let waited = started.elapsed();
        let tab = CefBrowserManager::global()
            .and_then(|chromium| chromium.tabs.get(view.id()))
            .ok_or(CLOSED)?;
        let found = call(view, "waitCheck", json!({})).await.unwrap_or_default();
        let at = found["url"].as_str().unwrap_or("");
        if at.starts_with("chrome-error:") {
            return Err(NOT_OPENED.to_owned());
        }
        let arrived = !at.is_empty()
            && at != "about:blank"
            && before.is_none_or(|mark| found["mark"].as_str() != Some(mark));
        if arrived {
            // A site's own check of the browser passes by itself in a few seconds.
            let checking = found["challenge"] == true && waited < Duration::from_secs(20);
            if found["ready"] == true && !checking {
                return Ok(Landed::Page);
            }
            if waited > Duration::from_secs(30) {
                return Ok(Landed::Loading);
            }
        } else {
            if let Some(name) = file_since(view.id(), begun) {
                return Ok(Landed::File(name));
            }
            let stopped = !tab.loading && waited > Duration::from_secs(4);
            if stopped || waited > Duration::from_secs(25) {
                return Err(NOT_OPENED.to_owned());
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

fn file_since(tab: &str, begun: chrono::DateTime<Utc>) -> Option<String> {
    CefBrowserManager::global()?
        .downloads
        .list()
        .into_iter()
        .find(|file| file.tab_id == tab && file.started_at >= begun)
        .map(|file| file.suggested_name)
}

/// A folder of the job's own. What the job itself put there can't lead Misty out of it.
pub(super) fn own_folder(job_folder: &Path, name: &str) -> Result<PathBuf, String> {
    let gone = |_| "The job's folder can't be used.".to_owned();
    if !job_folder.is_absolute() {
        return Err("The job's folder can't be used.".to_owned());
    }
    let inside = fs::canonicalize(job_folder).map_err(gone)?.join(name);
    match fs::symlink_metadata(&inside) {
        Ok(found) if found.is_dir() => Ok(inside),
        Ok(_) => Err(format!(
            "The job's folder has a file called {name} where Misty needs a folder. Rename it."
        )),
        Err(_) => fs::create_dir(&inside).map_err(gone).map(|()| inside),
    }
}

//! Opening a page for a chat, waking one that sleeps, and searching the web.

use std::time::Duration;

use misty_agents::tools::PageStep;
use misty_cef::tab::{TabBounds, TabCreateSpec};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

use super::{
    about, asks_sign_in, check, end_view, more, page_of, pages, profile, seen, told_closed, with,
    woken, ChatPage, Step, CHANGED, CLOSED, TAB_PREFIX,
};
use crate::agents::run_control::local_tools::tools_window_label_of_run;
use crate::browser::agent_pages::page::{record, AgentPage};
use crate::browser::agent_pages::page_agent::call;
use crate::browser::bot_pages::open::{
    found_on, landed, results_on, search_address, search_words, sent_to, web_address, Landed,
    NOT_OPENED, NO_BROWSER,
};
use crate::browser::bot_pages::{blocked, links, read, sign_in};
use crate::browser::{
    app_windows, cef_bridge, register_session, BrowserSessionState, PARKED_POSITION,
};

const MOST_PAGES: usize = 20;
const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 800.0;

/// How long opening a page waits for its website. The tab shows right away, and the next step on the page waits for
/// the rest. An agent that gets the page's words with it is spared asking for them, which takes longer than this.
const ANSWER_AFTER: Duration = Duration::from_millis(1500);
/// How much of a page's words come with opening it. Reading the page gives the rest.
const FIRST_WORDS: usize = 6_000;

/// Pages are made one at a time, so a page two sides wake at once gets one view.
static MAKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) async fn open(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let place = step.text("place");
    if !matches!(place, "" | "chat" | "browser" | "float") {
        return Err("Say where with place: chat, browser or float.".to_owned());
    }
    let answer = opened(app, step).await?;
    let tab = answer["tabId"].as_str().unwrap_or("");
    if !place.is_empty() {
        if let Some(view) = live(app, tab)? {
            more::shown_at(app, step, tab, &view, place);
        }
    }
    Ok(answer)
}

/// Goes back or forward in a page's history, or loads it again.
pub(super) async fn again(app: &AppHandle, step: &Step, action: PageStep) -> Result<Value, String> {
    let (tab, _) = page_of(step)?;
    let view = awake(app, step, &tab).await?;
    super::refuse_while_taken(step)?;
    let (entry, url) = match action {
        PageStep::Back => view.in_history(-1).await?,
        PageStep::Forward => view.in_history(1).await?,
        _ => (0, view.url().map_err(|_| CLOSED.to_owned())?),
    };
    if let Some(why) = blocked(&url) {
        return Err(why);
    }
    let token = uuid::Uuid::new_v4().to_string();
    let before = view.url().map_err(|_| CLOSED.to_owned())?;
    let marked = call(&view, "mark", json!({ "token": token })).await.is_ok();
    if action == PageStep::Reload {
        let fresh = step.arguments["force"] == true;
        view.cdp("Page.reload", json!({ "ignoreCache": fresh }))
            .await?;
    } else {
        view.cdp("Page.navigateToHistoryEntry", json!({ "entryId": entry }))
            .await?;
    }
    if let Some(page) = pages().get_mut(&tab) {
        page.clicked = None;
    }
    // A page that changes its own address stays the same document, which still has the mark.
    for _ in 0..8 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let now = call(&view, "waitCheck", json!({}))
            .await
            .unwrap_or_default();
        let same = marked && now["mark"].as_str() == Some(token.as_str());
        if same && view.url().is_ok_and(|now| now != before) {
            return shown(step, &tab, &view, &url, Ok(Landed::Page)).await;
        }
        if !same && !now.is_null() {
            break;
        }
    }
    let landed = landed(&view, marked.then_some(token.as_str())).await;
    shown(step, &tab, &view, &url, landed).await
}

async fn opened(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let url = web_address(step.text("url"))?;
    if step.text("mode") == "my_sites" {
        return Err("Only a Bot has websites of its own. Leave out mode.".to_owned());
    }
    if let Some(why) = blocked(&url) {
        return Err(why);
    }
    if !step.text("tabId").is_empty() {
        let (tab, _) = page_of(step)?;
        let answer = go(app, step, &tab, &url).await?;
        return with_first_words(app, step, answer).await;
    }
    let answer = show_new(app, step, &url, false).await?;
    with_first_words(app, step, answer).await
}

/// Adds what a page that just opened says. Without it the answer is still right, so only a sign-in replaces it.
async fn with_first_words(app: &AppHandle, step: &Step, answer: Value) -> Result<Value, String> {
    if answer["needsSignIn"] == true || answer["loading"] == true || !answer["file"].is_null() {
        return Ok(answer);
    }
    let tab = answer["tabId"].as_str().unwrap_or("").to_owned();
    let Some(view) = live(app, &tab)? else {
        return Ok(answer);
    };
    let before = about(&tab, &view);
    let Ok(found) = read::text_of(&view, "").await else {
        return Ok(answer);
    };
    let all = found["text"].as_str().unwrap_or("");
    let text: String = all.chars().take(FIRST_WORDS).collect();
    if text.is_empty() {
        return Ok(answer);
    }
    let cut = found["truncated"] == true || text.len() < all.len();
    let more = json!({ "text": text, "truncated": cut });
    Ok(seen(step, &tab, &view, &before, more)
        .await
        .unwrap_or(answer))
}

pub(super) async fn search(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let query = search_words(&step.arguments)?;
    let url = search_address(&query)?;
    let earlier = pages()
        .iter()
        .find(|(_, page)| page.searches && step.owns(page))
        .map(|(tab, _)| tab.clone());
    let answer = match earlier {
        Some(tab) => go(app, step, &tab, &url).await?,
        None => show_new(app, step, &url, true).await?,
    };
    if answer["needsSignIn"] == true {
        return Ok(answer);
    }
    let tab = answer["tabId"].as_str().unwrap_or("").to_owned();
    let view = awake(app, step, &tab).await?;
    let results = results_on(&view).await?;
    Ok(with(answer, found_on(&view, &query, results).await?))
}

/// A new page nobody has heard of yet. It closes again unless it is kept: when it didn't open, or when
/// nobody waits for the answer any more.
struct Fresh<'a> {
    app: &'a AppHandle,
    account: &'a str,
    tab: String,
    kept: bool,
}

impl Drop for Fresh<'_> {
    fn drop(&mut self) {
        if self.kept {
            return;
        }
        if let Some(page) = pages().remove(&self.tab) {
            end_view(self.app, &page);
        }
        told_closed(self.app, self.account, &self.tab);
    }
}

async fn show_new(
    app: &AppHandle,
    step: &Step,
    url: &Url,
    searches: bool,
) -> Result<Value, String> {
    let tab = format!("{TAB_PREFIX}{}", uuid::Uuid::new_v4().simple());
    {
        let mut pages = pages();
        if pages.values().filter(|page| step.owns(page)).count() >= MOST_PAGES {
            return Err(format!(
                "This chat has {MOST_PAGES} pages open. Close one with browser_close first."
            ));
        }
        pages.insert(
            tab.clone(),
            ChatPage {
                account: step.account.clone(),
                chat: step.chat.clone(),
                view: String::new(),
                url: url.to_string(),
                title: String::new(),
                searches,
                arriving: false,
                used: super::tick(),
                clicked: None,
            },
        );
    }
    let mut fresh = Fresh {
        app,
        account: &step.account,
        tab: tab.clone(),
        kept: false,
    };
    let view = made(app, step, &tab, url).await?;
    let arrived = landed(&view, None);
    let landed = if searches {
        arrived.await
    } else {
        match tokio::time::timeout(ANSWER_AFTER, arrived).await {
            Ok(landed) => landed,
            Err(_) => {
                if let Some(page) = pages().get_mut(&tab) {
                    page.arriving = true;
                }
                fresh.kept = true;
                return Ok(json!({
                    "tabId": tab,
                    "url": sign_in::clean(url).to_string(),
                    "title": "",
                    "loading": true,
                    "message": "The page is open and still loading. The person can see it. To work on it, call the next browser tool, which waits for it.",
                }));
            }
        }
    };
    let answer = shown(step, &tab, &view, url, landed).await?;
    fresh.kept = true;
    Ok(answer)
}

/// Brings an address up in a page the chat has already.
async fn go(app: &AppHandle, step: &Step, tab: &str, url: &Url) -> Result<Value, String> {
    if let Some(page) = pages().get_mut(tab) {
        page.searches &= links::is_search_engine(url);
        page.arriving = false;
        page.clicked = None;
    }
    let (view, landed) = match live(app, tab)? {
        Some(view) => {
            super::refuse_while_taken(step)?;
            let landed = sent_to(&view, url).await;
            (view, landed)
        }
        None => {
            let view = made(app, step, tab, url).await?;
            let landed = landed(&view, None).await;
            (view, landed)
        }
    };
    shown(step, tab, &view, url, landed).await
}

fn in_chat_words(why: String) -> String {
    if why == NOT_OPENED {
        "That page didn't open. The website may be unreachable, or it sent the browser on to an address Misty keeps agents away from.".to_owned()
    } else {
        why
    }
}

/// Says what is there after an address was brought up.
async fn shown(
    step: &Step,
    tab: &str,
    view: &AgentPage,
    url: &Url,
    landed: Result<Landed, String>,
) -> Result<Value, String> {
    let landed = landed.map_err(in_chat_words)?;
    if let Landed::File(name) = landed {
        return Ok(with(
            about(tab, view),
            json!({
                "file": name,
                "message": "That address is a file. It is saved in the person's Downloads folder; browser_downloads_list says where, and when it is complete.",
            }),
        ));
    }
    match check(step, tab, view).await {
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
    let mut answer = about(tab, view);
    if matches!(landed, Landed::Loading) {
        answer["loading"] = json!(true);
    }
    Ok(answer)
}

/// The page's view, when it doesn't sleep.
fn live(app: &AppHandle, tab: &str) -> Result<Option<AgentPage>, String> {
    if tab.starts_with(super::mine::PREFIX) {
        return AgentPage::open(app, tab).map(Some);
    }
    let view = pages().get(tab).ok_or(CLOSED)?.view.clone();
    if view.is_empty() {
        return Ok(None);
    }
    let page = AgentPage::open(app, &view).ok();
    if page.is_none() {
        super::slept(&view, false);
    }
    Ok(page)
}

/// The page's view. One that sleeps opens again where it was, and one that was only just opened is waited for.
pub(super) async fn awake(app: &AppHandle, step: &Step, tab: &str) -> Result<AgentPage, String> {
    if let Some(view) = live(app, tab)? {
        if pages().get(tab).is_some_and(|page| page.arriving) {
            let landed = landed(&view, None).await.map_err(in_chat_words)?;
            if let Some(page) = pages().get_mut(tab) {
                page.arriving = false;
            }
            if let Landed::File(name) = landed {
                return Err(format!(
                    "That address is a file, not a page. {name} is saved in the person's Downloads folder."
                ));
            }
        }
        return Ok(view);
    }
    let url = pages().get(tab).ok_or(CLOSED)?.url.clone();
    let url = web_address(&url)?;
    let view = made(app, step, tab, &url).await?;
    landed(&view, None).await?;
    Ok(view)
}

/// Makes the view of a page beside its chat, out of sight until the person looks at it there.
async fn made(app: &AppHandle, step: &Step, tab: &str, url: &Url) -> Result<AgentPage, String> {
    let _one = MAKING.lock().await;
    if let Some(view) = live(app, tab)? {
        return Ok(view);
    }
    let window = tools_window_label_of_run(app, &step.run_id)
        .await
        .filter(|label| app_windows::is_person_window(label))
        .and_then(|label| app.get_window(&label))
        .or_else(|| app_windows::primary(app))
        .ok_or("Misty has no window on this computer, so it can't open pages. Its owner has to open Misty first.")?;
    let owner = window.label().to_owned();
    let person =
        app_windows::profile_for_owner(&owner).ok_or("Only a profile's window can open pages.")?;
    let id = format!("agent-{}", uuid::Uuid::new_v4());
    let state = app.state::<BrowserSessionState>();
    register_session(&state, &id, tab)?;
    if let Some(session) = state
        .sessions
        .lock()
        .map_err(|_| "Browser state is unavailable.")?
        .get_mut(&id)
    {
        session.agent_run_id = Some(step.run_id.clone());
        session.profile = Some(person);
        session.window.clone_from(&owner);
    }
    let spec = TabCreateSpec {
        id: id.clone(),
        url: url.to_string(),
        profile_id: profile(&step.account, &step.chat),
        bounds: TabBounds {
            x: PARKED_POSITION.x,
            y: PARKED_POSITION.y,
            width: WIDTH,
            height: HEIGHT,
        },
        scope_id: tab.to_owned(),
        headless: true,
        is_agent_tab: true,
        start_script: String::new(),
    };
    let made = cef_bridge::create_tab(app, window, spec).await;
    if !matches!(made, Ok(true)) || !woken(tab, &id) {
        let _ = crate::browser::close_browser_webview(
            app.clone(),
            app.state::<BrowserSessionState>(),
            crate::browser::BrowserWebviewIdRequest { id },
        );
        return Err(match made {
            Ok(true) => CLOSED.to_owned(),
            Ok(false) => NO_BROWSER.to_owned(),
            Err(error) => error,
        });
    }
    let _ = app.emit_to(
        owner.as_str(),
        CHANGED,
        json!({
            "change": "opened",
            "tabId": tab,
            "viewId": id,
            "conversationId": step.chat,
            "runId": step.run_id,
            "url": url.to_string(),
        }),
    );
    let _ = app.emit_to(
        owner.as_str(),
        "misty://browser-reveal",
        json!({ "id": id }),
    );
    // Chromium takes a moment to list a page it just made.
    for _ in 0..20 {
        if let Ok(view) = AgentPage::open(app, &id) {
            let recorded = view.clone();
            tauri::async_runtime::spawn(async move {
                // A page without a record of its console still works.
                let _ = record::start(&recorded).await;
            });
            return Ok(view);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(CLOSED.to_owned())
}

/// What a page that asks for a sign-in answers after a click led to it.
pub(super) fn sign_in_at(tab: &str, view: &AgentPage) -> Result<Value, String> {
    let url = view.url().map_err(|_| CLOSED.to_owned())?;
    Ok(asks_sign_in(tab, &url))
}

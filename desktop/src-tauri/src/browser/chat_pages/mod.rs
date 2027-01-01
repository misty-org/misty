//! The pages an ordinary chat's agent works on. They show among the tabs beside that chat, in a profile of the chat's
//! own that lives in memory: signed out, with no extensions, and never the person's.
//!
//! A page belongs to the chat, not to one answer in it, so the agent finds it again in the next message. The page may
//! sleep in between, or when memory runs short, and opens again where it was. The person or the agent closes it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use misty_agents::tools::{BrowserHostAction, PageStep};
use misty_cef::profile::AGENT_CHAT_PREFIX;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use url::Url;

use super::bot_browser::validate_id;
use super::bot_pages::{
    act::{self, Touch},
    open::web_address,
    read, sign_in, with, FOLLOWS_CLICK,
};
use crate::agents::run_control::browser_log::{self, LogEntryIn};
use crate::agents::run_control::take_over;
use crate::agents::run_control::windows::emit_to_own;
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::agent_pages::page_agent::steps;

mod click;
mod mine;
mod more;
mod open;

/// What a chat's pages do, for the strip of tabs beside the chat.
const CHANGED: &str = "misty://agent-chat-page";
const TAB_PREFIX: &str = "chat-page-";
/// How wide the browser log's picture of a page is.
const LOGGED_WIDTH: f64 = 800.0;
const CLOSED: &str = "That page isn't open anymore. Open it again.";

/// One step the agent of a chat asks for.
pub(crate) struct Step {
    pub account: String,
    pub chat: String,
    pub run_id: String,
    pub action: String,
    pub arguments: Value,
    pub folder: PathBuf,
    /// Who acts, for the limits in the person's permit.
    pub line: Option<misty_agents::permits::person::Line>,
}

impl Step {
    fn text(&self, name: &str) -> &str {
        self.arguments[name].as_str().unwrap_or("").trim()
    }

    /// It names a tab of the person's own.
    fn is_mine(&self) -> bool {
        self.text("tabId").starts_with(mine::PREFIX)
    }

    fn owns(&self, page: &ChatPage) -> bool {
        page.account == self.account && page.chat == self.chat
    }
}

#[derive(Clone, Debug)]
struct ChatPage {
    account: String,
    chat: String,
    /// Chromium's page. Empty while it sleeps.
    view: String,
    /// Where it is, or was when it fell asleep.
    url: String,
    title: String,
    /// Where the chat's searches are shown, one after another.
    searches: bool,
    /// The agent was told that it opens before the website answered.
    arriving: bool,
    /// Counts up with every step, so the page used last is known.
    used: u64,
    clicked: Option<Instant>,
}

/// Every chat's pages, by the ID the agent and the strip of tabs know them by.
static PAGES: LazyLock<Mutex<HashMap<String, ChatPage>>> = LazyLock::new(Mutex::default);

fn pages() -> MutexGuard<'static, HashMap<String, ChatPage>> {
    PAGES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tick() -> u64 {
    static USED: AtomicU64 = AtomicU64::new(1);
    USED.fetch_add(1, Ordering::Relaxed)
}

/// Does one step and answers with JSON for the agent, or with one plain sentence that says why not.
pub(crate) async fn run(app: &AppHandle, mut step: Step) -> Result<Value, String> {
    step.account = validate_id(&step.account, "account")?;
    step.chat = validate_id(&step.chat, "chat")?;
    step.run_id = validate_id(&step.run_id, "run")?;
    refuse_while_taken(&step)?;
    let action = BrowserHostAction::named(&step.action)
        .ok_or_else(|| format!("Misty's browser can't do “{}”.", step.action))?;
    if step.is_mine() {
        mine::may(app, &step, action)?;
    }
    let acting = Acting::on(app, &step);
    let started = Instant::now();
    let outcome = match action {
        BrowserHostAction::Open => open::open(app, &step).await,
        BrowserHostAction::Search => open::search(app, &step).await,
        BrowserHostAction::Close => close(app, &step),
        BrowserHostAction::Read => reading(app, &step, Reading::Text).await,
        BrowserHostAction::Snapshot => reading(app, &step, Reading::Tree).await,
        BrowserHostAction::Find => reading(app, &step, Reading::Matches).await,
        BrowserHostAction::Visual => reading(app, &step, Reading::Picture).await,
        BrowserHostAction::Pdf => pdf(app, &step).await,
        BrowserHostAction::DownloadsList => Ok(downloads(&step)),
        BrowserHostAction::Scroll => scroll(app, &step).await,
        BrowserHostAction::Click => click::touch(app, &step, Touch::Click).await,
        BrowserHostAction::Type => click::touch(app, &step, Touch::Write).await,
        BrowserHostAction::Wait => wait(app, &step).await,
        BrowserHostAction::SignIn => {
            Err("Only a Bot asks its owner to sign in to a website.".to_owned())
        }
        BrowserHostAction::Step(what) => more::run(app, &step, what).await,
    };
    log(app, &step, action, &outcome, started).await;
    let mut answer = outcome?;
    drop(acting);
    // The person may have taken the page while the step ran. What it saw stays with them then.
    refuse_while_taken(&step)?;
    if take_over::take_returned(&step.run_id) {
        answer["note"] = json!(take_over::HANDED_BACK);
    }
    Ok(answer)
}

/// Puts a step in the run's browser log. A page that asks for a sign-in, or that the person took, isn't pictured.
async fn log(
    app: &AppHandle,
    step: &Step,
    action: BrowserHostAction,
    outcome: &Result<Value, String>,
    started: Instant,
) {
    if matches!(
        action,
        BrowserHostAction::DownloadsList | BrowserHostAction::Step(PageStep::Pages)
    ) {
        return;
    }
    let answer = outcome.as_ref().unwrap_or(&Value::Null);
    let said = |field: &str| answer[field].as_str().unwrap_or("").to_owned();
    let tab = Some(said("tabId"))
        .filter(|tab| !tab.is_empty())
        .unwrap_or_else(|| step.text("tabId").to_owned());
    let page = pages().get(&tab).filter(|page| step.owns(page)).cloned();
    let opens = matches!(action, BrowserHostAction::Open | BrowserHostAction::Search);
    let asked = ["url", "query", "label", "selector"]
        .into_iter()
        .map(|name| step.text(name))
        .find(|text| !text.is_empty())
        .unwrap_or("");
    let entry = LogEntryIn {
        run_id: step.run_id.clone(),
        scope_id: tab,
        operation: format!("browser.{}", action.as_action_str()),
        target: [said("clicked"), said("typed")]
            .into_iter()
            .find(|name| !name.is_empty())
            .unwrap_or_else(|| asked.to_owned()),
        url: said("url"),
        title: said("title"),
        verdict: if opens && outcome.is_ok() {
            "navigated"
        } else {
            ""
        }
        .to_owned(),
        state: if outcome.is_ok() {
            "completed"
        } else {
            "failed"
        }
        .to_owned(),
        error: outcome.as_ref().err().cloned().unwrap_or_default(),
        duration_ms: i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX),
        ..LogEntryIn::default()
    };
    let shown = outcome.is_ok() && answer["needsSignIn"] != true && answer["loading"] != true;
    let view = page.map(|page| page.view).filter(|_| shown);
    let (from, run) = (app.clone(), step.run_id.clone());
    browser_log::note(app, step.account.clone(), entry, async move {
        if take_over::refusal(&run, "browser.visual").is_some() {
            return None;
        }
        let view = AgentPage::open(&from, &view?).ok()?;
        let picture = view.picture(Some(LOGGED_WIDTH)).await.ok()?;
        // It may have moved on to a sign-in meanwhile.
        let asks = sign_in::asks(&view, &view.url().ok()?).await.ok()?;
        (!asks).then_some(picture)
    })
    .await;
}

fn refuse_while_taken(step: &Step) -> Result<(), String> {
    let tool = format!("browser.{}", step.action);
    take_over::refusal(&step.run_id, &tool).map_or(Ok(()), |why| Err(why.to_owned()))
}

/// Marks a page as in use while a step runs, so the strip of tabs neither closes it nor lets it sleep.
struct Acting<'a> {
    app: &'a AppHandle,
    step: &'a Step,
    tab: Option<String>,
}

impl<'a> Acting<'a> {
    fn on(app: &'a AppHandle, step: &'a Step) -> Self {
        let tab = step.text("tabId");
        let own = pages().get(tab).is_some_and(|page| step.owns(page));
        let acting = Self {
            app,
            step,
            tab: own.then(|| tab.to_owned()),
        };
        acting.tell(true);
        acting
    }

    fn tell(&self, busy: bool) {
        if let Some(tab) = &self.tab {
            tell(
                self.app,
                &self.step.account,
                &json!({ "change": "acting", "tabId": tab, "runId": self.step.run_id, "busy": busy }),
            );
        }
    }
}

impl Drop for Acting<'_> {
    fn drop(&mut self) {
        self.tell(false);
    }
}

fn tell(app: &AppHandle, account: &str, change: &Value) {
    emit_to_own(app, account, CHANGED, change.clone());
}

fn told_closed(app: &AppHandle, account: &str, tab: &str) {
    tell(app, account, &json!({ "change": "closed", "tabId": tab }));
}

/// The page a step names. Another chat's page reads as a closed one.
fn page_of(step: &Step) -> Result<(String, ChatPage), String> {
    let tab = step.text("tabId");
    if tab.is_empty() {
        return Err("Say which page with tabId. browser_open gives it.".to_owned());
    }
    if step.is_mine() {
        // `run` made sure of it before the step began.
        let page = ChatPage {
            account: step.account.clone(),
            chat: step.chat.clone(),
            view: tab.to_owned(),
            url: String::new(),
            title: String::new(),
            searches: false,
            arriving: false,
            used: 0,
            clicked: None,
        };
        return Ok((tab.to_owned(), page));
    }
    let mut pages = pages();
    let Some(page) = pages.get_mut(tab).filter(|page| step.owns(page)) else {
        return Err(closed_but(step, &pages));
    };
    page.used = tick();
    Ok((tab.to_owned(), page.clone()))
}

/// Says that a page is closed, and which ones this chat still has, so the agent finds them in a later message.
fn closed_but(step: &Step, pages: &HashMap<String, ChatPage>) -> String {
    let mut open: Vec<_> = pages.iter().filter(|(_, page)| step.owns(page)).collect();
    if open.is_empty() {
        return CLOSED.to_owned();
    }
    open.sort_by_key(|(_, page)| std::cmp::Reverse(page.used));
    let list: Vec<String> = open
        .iter()
        .take(8)
        .map(|(tab, page)| {
            let at = Url::parse(&page.url)
                .map(|url| sign_in::clean(&url).to_string())
                .unwrap_or_default();
            format!("{tab} at {at}")
        })
        .collect();
    format!(
        "{CLOSED} This chat still has these pages open: {}.",
        list.join("; ")
    )
}

fn close(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (tab, _) = page_of(step)?;
    if let Some(page) = pages().remove(&tab) {
        end_view(app, &page);
    }
    told_closed(app, &step.account, &tab);
    Ok(json!({ "tabId": tab, "url": "", "title": "", "closed": true }))
}

fn end_view(app: &AppHandle, page: &ChatPage) {
    use tauri::Manager as _;
    if page.view.is_empty() {
        return;
    }
    let ended = crate::browser::close_browser_webview(
        app.clone(),
        app.state::<crate::browser::BrowserSessionState>(),
        crate::browser::BrowserWebviewIdRequest {
            id: page.view.clone(),
        },
    );
    if let Err(error) = ended {
        eprintln!("A chat's page couldn't be closed: {error}");
    }
}

/// The step's page, awake and known not to ask for a sign-in, or the answer that says it does.
type Ready = Result<AgentPage, Value>;

async fn ready(app: &AppHandle, step: &Step) -> Result<(String, Ready), String> {
    let (tab, _) = page_of(step)?;
    let view = open::awake(app, step, &tab).await?;
    let asks = check(step, &tab, &view).await?;
    Ok((tab, asks.map_or(Ok(view), Err)))
}

/// Checks a page before and after it is read or touched. `Some` is the answer for a page that asks for a sign-in.
async fn check(step: &Step, tab: &str, view: &AgentPage) -> Result<Option<Value>, String> {
    refuse_while_taken(step)?;
    let url = view.url().map_err(|_| CLOSED.to_owned())?;
    if let Some(why) = super::bot_pages::blocked(&url) {
        return Err(why);
    }
    if sign_in::asks(view, &url).await? {
        return Ok(Some(asks_sign_in(tab, &url)));
    }
    refuse_while_taken(step)?;
    if let Some(page) = pages().get_mut(tab) {
        page.url = url.to_string();
        page.title = view.title();
    }
    Ok(None)
}

fn asks_sign_in(tab: &str, url: &Url) -> Value {
    json!({
        "tabId": tab,
        "url": sign_in::clean(url).to_string(),
        "title": "Sign-in needed",
        "needsSignIn": true,
        "message": "This page asks someone to sign in, so you can't read, picture or click it. The person can take over and sign in on the page itself, which is open in Misty's browser, and hand it back. Never ask for a password. Use another page, or tell them what you need it for and stop.",
    })
}

/// The fields every answer about a page starts with.
fn about(tab: &str, view: &AgentPage) -> Value {
    json!({
        "tabId": tab,
        "url": view.url().map(|url| url.to_string()).unwrap_or_default(),
        "title": view.title(),
    })
}

enum Reading {
    Text,
    Tree,
    Matches,
    Picture,
}

async fn reading(app: &AppHandle, step: &Step, what: Reading) -> Result<Value, String> {
    let query = step.text("query");
    if matches!(what, Reading::Matches) && query.is_empty() {
        return Err("Say what to find.".to_owned());
    }
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let before = about(&tab, &view);
    let more = match what {
        Reading::Text => read::text_of(&view, step.text("selector")).await?,
        Reading::Tree => read::tree_of(&view).await?,
        Reading::Matches => read::matches_of(&view, query).await?,
        Reading::Picture => read::picture_of(&view, &step.arguments).await?,
    };
    seen(step, &tab, &view, &before, more).await
}

/// Checks the page once more after it was read, so what a sign-in page showed meanwhile is dropped.
async fn seen(
    step: &Step,
    tab: &str,
    view: &AgentPage,
    before: &Value,
    more: Value,
) -> Result<Value, String> {
    if let Some(answer) = check(step, tab, view).await? {
        return Ok(answer);
    }
    let answer = about(tab, view);
    if answer["url"] != before["url"] {
        return Err("The page moved on while it was read. Read it again.".to_owned());
    }
    Ok(with(answer, more))
}

async fn pdf(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let before = about(&tab, &view);
    let bytes = view.pdf().await?;
    // Nothing is saved before the page is known to be the same one still.
    let answer = seen(step, &tab, &view, &before, json!({})).await?;
    if answer["needsSignIn"] == true {
        return Ok(answer);
    }
    let folder = step.folder.clone();
    let made = tauri::async_runtime::spawn_blocking(move || {
        // A chat without a project gets its folder with its first file.
        misty_core::files::fs::create_dir_all(&folder).map(|()| folder)
    })
    .await
    .map_err(|error| error.to_string())?;
    let folder = made.map_err(|_| "The chat's folder can't be used.".to_owned())?;
    let name = read::pdf_name(step.text("filename"), &view.title());
    let file = read::saved_pdf(&folder, name, bytes).await?;
    Ok(with(answer, json!({ "file": file })))
}

/// The files this chat's pages saved, newest first.
fn downloads(step: &Step) -> Value {
    let profile = profile(&step.account, &step.chat);
    read::downloaded(|file| file.profile_id == profile)
}

async fn scroll(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let delta = act::how_far(&step.arguments)?;
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let moved = act::scrolled(&view, delta).await?;
    if let Some(answer) = check(step, &tab, &view).await? {
        return Ok(answer);
    }
    let mut answer = about(&tab, &view);
    for field in act::SCROLLED {
        answer[field] = moved[field].clone();
    }
    Ok(answer)
}

async fn wait(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (tab, _) = page_of(step)?;
    let view = open::awake(app, step, &tab).await?;
    let (started, most) = (Instant::now(), act::how_long(&step.arguments));
    loop {
        // Nothing is asked of the page before it is known not to be a sign-in page.
        let readable = match check(step, &tab, &view).await {
            Ok(Some(answer)) => return Ok(answer),
            Ok(None) => true,
            Err(why) if why == sign_in::STILL_LOADING => false,
            Err(why) => return Err(why),
        };
        let met = readable && steps::arrived(&view, &step.arguments).await?;
        let waited = started.elapsed();
        if met || waited >= most {
            let mut answer = if readable {
                about(&tab, &view)
            } else {
                let url = view.url().map_err(|_| CLOSED.to_owned())?;
                json!({ "tabId": tab, "url": sign_in::clean(&url).to_string(), "title": "" })
            };
            answer["met"] = json!(met);
            answer["waitedMs"] = json!(u64::try_from(waited.as_millis()).unwrap_or(u64::MAX));
            return Ok(answer);
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
}

/// The profile of one chat's pages. It lives in memory and goes with the last of them.
fn profile(account: &str, chat: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(account.as_bytes());
    hash.update([0]);
    hash.update(chat.as_bytes());
    format!("{AGENT_CHAT_PREFIX}{}", &hex::encode(hash.finalize())[..32])
}

/// Whether a scope names a chat's page, open or not.
pub(crate) fn is_scope(scope: &str) -> bool {
    scope.starts_with(TAB_PREFIX)
}

/// The profile a page must open in when the strip of tabs wakes it. Nothing for a page of another kind.
pub(in crate::browser) fn profile_to_wake(
    scope: &str,
    view: &str,
) -> Result<Option<String>, String> {
    if !is_scope(scope) {
        return Ok(None);
    }
    match pages().get(scope) {
        Some(page) if page.view.is_empty() && crate::browser::is_agent_page(view) => {
            Ok(Some(profile(&page.account, &page.chat)))
        }
        Some(_) => Err("This page is open already.".to_owned()),
        None => Err("This page is closed.".to_owned()),
    }
}

/// Notes the view a page woke up in. `false` when it was closed or woken by someone else meanwhile.
pub(in crate::browser) fn woken(scope: &str, view: &str) -> bool {
    match pages().get_mut(scope) {
        Some(page) if page.view.is_empty() => {
            view.clone_into(&mut page.view);
            true
        }
        _ => false,
    }
}

/// The strip of tabs put a page to sleep. It wakes up where the person last saw it.
pub(in crate::browser) fn fell_asleep(view: &str, url: &str, title: &str) {
    let Some((_, tab)) = slept(view, false) else {
        return;
    };
    if let (Some(page), Ok(url)) = (pages().get_mut(&tab), web_address(url)) {
        page.url = url.to_string();
        title.clone_into(&mut page.title);
    }
}

/// Chromium closed a view. The page sleeps, unless it closed itself.
pub(crate) fn view_closed(app: &AppHandle, view: &str, by_itself: bool) {
    let Some((account, tab)) = slept(view, by_itself) else {
        return;
    };
    if by_itself {
        told_closed(app, &account, &tab);
    }
}

fn slept(view: &str, for_good: bool) -> Option<(String, String)> {
    let mut pages = pages();
    let (tab, account) = pages
        .iter()
        .find(|(_, page)| !page.view.is_empty() && page.view == view)
        .map(|(tab, page)| (tab.clone(), page.account.clone()))?;
    if for_good {
        pages.remove(&tab);
    } else if let Some(page) = pages.get_mut(&tab) {
        page.view.clear();
    }
    Some((account, tab))
}

/// The person closed a page, named by its view, or by its own ID while it sleeps.
pub(in crate::browser) fn closed_by_person(id: &str) {
    if id.is_empty() {
        return;
    }
    pages().retain(|tab, page| tab != id && page.view != id);
}

/// The account changed, so nobody's pages stay.
pub(in crate::browser) fn forget_all() {
    pages().clear();
}

/// Whether a view is a chat's page. When it asks for a new window, the same page goes there, if a click or the
/// person led to it. Anything else a page opens by itself is dropped.
pub(crate) fn follow_popup(app: &AppHandle, view: &str, address: &str) -> bool {
    let Some(page) = pages().values().find(|page| page.view == view).cloned() else {
        return false;
    };
    let led = page
        .clicked
        .is_some_and(|clicked| clicked.elapsed() < FOLLOWS_CLICK)
        || person_has(app, view);
    if let (true, Ok(url), Ok(view)) = (led, web_address(address), AgentPage::open(app, view)) {
        if super::bot_pages::blocked(&url).is_none() {
            // Chromium is still in the middle of asking, so the page moves on a moment later.
            tauri::async_runtime::spawn(async move { view.navigate(&url) });
        }
    }
    true
}

/// Whether the page takes the person's own clicks now.
fn person_has(app: &AppHandle, view: &str) -> bool {
    use tauri::Manager as _;
    app.state::<crate::browser::BrowserSessionState>()
        .sessions
        .lock()
        .is_ok_and(|sessions| {
            sessions
                .get(view)
                .is_some_and(|session| !session.agent_input_locked)
        })
}

#[cfg(test)]
mod tests;

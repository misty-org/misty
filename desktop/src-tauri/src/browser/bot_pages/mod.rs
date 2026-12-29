//! The pages a Bot's job opens in the Bot's own browser.
//!
//! The background program asks for one step at a time (`misty_core::protocol::agent_runs::AppAsk`), after its gate
//! allowed it. A step works only on a page the same job opened, never while the owner has the Bot's pages,
//! and never on a page that asks someone to sign in. Pages stay parked, out of sight, until the owner's
//! screen places one.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use misty_agents::tools::BrowserHostAction;
use misty_core::protocol::agent_runs::BotSite;
use serde_json::{json, Value};
use tauri::AppHandle;
use url::Url;

use crate::agents::run_control::take_over::TAKEN_OVER;
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::bot_browser;

pub(in crate::browser) mod act;
pub(in crate::browser) mod links;
pub(in crate::browser) mod open;
pub(in crate::browser) mod read;
pub(in crate::browser) mod sign_in;

pub(crate) use read::MOST_PICTURE;
pub(crate) use sign_in::shows_secret_field;

const CLOSED: &str = "That page isn't open anymore. Open it again.";
const ENDED: &str = "This job has ended, so its pages are closed.";
/// How long after a click a new window the page asks for counts as that click's.
pub(in crate::browser) const FOLLOWS_CLICK: Duration = Duration::from_secs(5);

/// One step a Bot's job asks for.
pub(crate) struct Step {
    pub account: String,
    pub bot_id: String,
    pub job_id: String,
    pub action: String,
    pub arguments: Value,
    pub sites: Vec<BotSite>,
    pub open_web: bool,
    pub folder: PathBuf,
}

impl Step {
    fn text(&self, name: &str) -> &str {
        self.arguments[name].as_str().unwrap_or("").trim()
    }

    fn job(&self) -> JobKey {
        (self.bot_id.clone(), self.job_id.clone())
    }
}

type JobKey = (String, String);

#[derive(Clone, Debug)]
struct BotPage {
    account: String,
    job: JobKey,
    /// The Bot's own website the page was opened on. Empty on the open web.
    site: String,
    open_web: bool,
    /// Where the job's searches are shown, one after another.
    searches: bool,
    /// The Misty window it lies in, and whether that window shows it now.
    window: String,
    shown: bool,
    /// Counts up with every step, so the page used last is known.
    used: u64,
    clicked: Option<Instant>,
}

#[derive(Default)]
struct Pages {
    open: HashMap<String, BotPage>,
    /// The addresses each job has seen on pages, which the open web is limited to.
    jobs: HashMap<JobKey, HashSet<String>>,
}

static PAGES: LazyLock<Mutex<Pages>> = LazyLock::new(Mutex::default);

fn pages() -> MutexGuard<'static, Pages> {
    PAGES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tick() -> u64 {
    static USED: AtomicU64 = AtomicU64::new(1);
    USED.fetch_add(1, Ordering::Relaxed)
}

/// Does one step and answers with JSON for the agent, or with one plain sentence that says why not.
pub(crate) async fn run(app: &AppHandle, mut step: Step) -> Result<Value, String> {
    step.account = bot_browser::validate_id(&step.account, "account")?;
    step.bot_id = bot_browser::validate_id(&step.bot_id, "Bot")?;
    step.job_id = bot_browser::validate_id(&step.job_id, "job")?;
    refuse_while_taken(&step)?;
    let action = BrowserHostAction::named(&step.action)
        .ok_or_else(|| format!("A Bot's browser can't do “{}”.", step.action))?;
    let answer = match action {
        BrowserHostAction::Open => open::open(app, &step).await,
        BrowserHostAction::Search => open::search(app, &step).await,
        BrowserHostAction::Close => close(app, &step).await,
        BrowserHostAction::Read => read::text(app, &step).await,
        BrowserHostAction::Snapshot => read::snapshot(app, &step).await,
        BrowserHostAction::Find => read::find(app, &step).await,
        BrowserHostAction::Visual => read::picture(app, &step).await,
        BrowserHostAction::Pdf => read::pdf(app, &step).await,
        BrowserHostAction::DownloadsList => Ok(read::downloads(&step)),
        BrowserHostAction::Scroll => act::scroll(app, &step).await,
        BrowserHostAction::Click => act::click(app, &step).await,
        BrowserHostAction::Wait => act::wait(app, &step).await,
        // The background program asks the owner, who signs in on a page of their own.
        BrowserHostAction::SignIn => Err("Ask for a sign-in with browser_sign_in.".to_owned()),
    }?;
    // The owner may have taken the page while the step ran. What it saw stays with them then.
    refuse_while_taken(&step)?;
    Ok(answer)
}

fn refuse_while_taken(step: &Step) -> Result<(), String> {
    if bot_browser::is_bot_paused(&step.account, &step.bot_id) {
        return Err(TAKEN_OVER.to_owned());
    }
    Ok(())
}

/// A job ended. Its pages close and the Bot's sign-ins are kept.
pub(crate) async fn done(app: &AppHandle, account: &str, bot_id: &str, job_id: &str) {
    let job = (bot_id.to_owned(), job_id.to_owned());
    pages().jobs.remove(&job);
    close_ended(app, account, bot_id).await;
}

/// Closes the pages of jobs that ended. One the owner took over and still has in front of them stays
/// until they hand it back.
pub(crate) async fn close_ended(app: &AppHandle, account: &str, bot_id: &str) {
    let held = bot_browser::is_bot_paused(account, bot_id);
    let closing = take_ended(account, bot_id, held);
    if closing.iter().any(|(_, page)| !page.open_web) {
        keep_sign_ins(app, bot_id).await;
    }
    for (tab, _) in closing {
        crate::browser::cef_bridge::close_tab(app, tab);
    }
}

fn take_ended(account: &str, bot_id: &str, held: bool) -> Vec<(String, BotPage)> {
    let mut pages = pages();
    let ended: Vec<String> = pages
        .open
        .iter()
        .filter(|(_, page)| page.job.0 == bot_id && page.account == account)
        .filter(|(_, page)| !pages.jobs.contains_key(&page.job))
        .filter(|(_, page)| !(held && page.shown))
        .map(|(tab, _)| tab.clone())
        .collect();
    ended
        .into_iter()
        .filter_map(|tab| pages.open.remove(&tab).map(|page| (tab, page)))
        .collect()
}

async fn keep_sign_ins(app: &AppHandle, bot_id: &str) {
    if let Err(error) = bot_browser::keep_bot_profile(app, bot_id).await {
        eprintln!("A Bot's sign-ins couldn't be kept: {error}");
    }
}

async fn close(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (tab, page) = page_of(step)?;
    pages().open.remove(&tab);
    if !page.open_web {
        keep_sign_ins(app, &step.bot_id).await;
    }
    crate::browser::cef_bridge::close_tab(app, tab.clone());
    Ok(json!({ "tabId": tab, "url": "", "title": "", "closed": true }))
}

/// The page a step names. Another job's page, or another Bot's, reads as a closed one.
fn page_of(step: &Step) -> Result<(String, BotPage), String> {
    let tab = step.text("tabId");
    if tab.is_empty() {
        return Err("Say which page with tabId. browser_open gives it.".to_owned());
    }
    let mut pages = pages();
    let page = pages
        .open
        .get_mut(tab)
        .filter(|page| page.job == step.job() && page.account == step.account)
        .ok_or(CLOSED)?;
    page.used = tick();
    Ok((tab.to_owned(), page.clone()))
}

/// What a step may work on, or the answer that the owner has to sign in on the page first.
type Ready = Result<(AgentPage, BotPage), Value>;

/// Finds the step's page and checks where it is now, before anything on it is read or touched.
async fn ready(app: &AppHandle, step: &Step) -> Result<Ready, String> {
    let (tab, page) = page_of(step)?;
    let view = AgentPage::open(app, &tab).map_err(|_| {
        closed(&tab);
        CLOSED.to_owned()
    })?;
    let asks = check(app, step, &view, &page).await?;
    Ok(asks.map_or(Ok((view, page)), Err))
}

/// Checks a page again. `Some` is the answer for a page that asks for a sign-in.
async fn check(
    app: &AppHandle,
    step: &Step,
    view: &AgentPage,
    page: &BotPage,
) -> Result<Option<Value>, String> {
    refuse_while_taken(step)?;
    let url = view.url().map_err(|_| CLOSED.to_owned())?;
    if sign_in::asks(view, &url).await? {
        return Ok(Some(sign_in::answer(app, step, view, page, &url).await));
    }
    refuse_while_taken(step)?;
    if page.open_web {
        if let Some(why) = blocked(&url) {
            return Err(why);
        }
    } else if site_of(&step.sites, &url).is_none() {
        return Err(format!(
            "This page is on {} now, which isn't one of this Bot's websites. Open one of its websites again.",
            url.host_str().unwrap_or("another site")
        ));
    }
    Ok(None)
}

/// The name of an address Misty never lets an agent use, as words for the agent.
pub(in crate::browser) fn blocked(url: &Url) -> Option<String> {
    let why = crate::browser::agent_pages::page_agent::site_blocked(url)?;
    Some(why.trim_start_matches("browser_site_blocked: ").to_owned())
}

/// The website on the Bot's card that an address belongs to, as its origin.
fn site_of(sites: &[BotSite], url: &Url) -> Option<String> {
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    sites.iter().find_map(|site| {
        let (origin, own) = bot_browser::normalize_origin(&site.origin).ok()?;
        let covered = host == own
            || host
                .strip_suffix(&own)
                .is_some_and(|before| before.ends_with('.'));
        covered.then_some(origin)
    })
}

/// The fields every answer about a page starts with.
fn about(view: &AgentPage) -> Value {
    json!({
        "tabId": view.id(),
        "url": view.url().map(|url| url.to_string()).unwrap_or_default(),
        "title": view.title(),
    })
}

/// Forgets a page that closed, whoever closed it.
pub(crate) fn closed(tab: &str) {
    pages().open.remove(tab);
}

/// Whether a window may show this tab. A Bot's page shows only in the window it lies in.
pub(crate) fn may_show(tab: &str, window: &str) -> bool {
    match pages().open.get_mut(tab) {
        Some(page) if page.window == window => {
            page.shown = true;
            true
        }
        Some(_) => false,
        None => true,
    }
}

pub(crate) fn hidden(tab: &str) {
    if let Some(page) = pages().open.get_mut(tab) {
        page.shown = false;
    }
}

pub(crate) fn is_bot_page(tab: &str) -> bool {
    pages().open.contains_key(tab)
}

/// Every page the Bot has open, the one it used last first.
pub(crate) fn of_bot(account: &str, bot_id: &str) -> Vec<String> {
    let pages = pages();
    let mut open: Vec<(&String, u64)> = pages
        .open
        .iter()
        .filter(|(_, page)| page.job.0 == bot_id && page.account == account)
        .map(|(tab, page)| (tab, page.used))
        .collect();
    open.sort_by_key(|(_, used)| std::cmp::Reverse(*used));
    open.into_iter().map(|(tab, _)| tab.clone()).collect()
}

/// A page asked for a new window. The same page goes there, when a click or the owner led to it.
/// Anything else a page opens by itself is dropped.
pub(crate) fn follow_popup(app: &AppHandle, tab: &str, address: &str) {
    let led = {
        let pages = pages();
        let Some(page) = pages.open.get(tab) else {
            return;
        };
        page.clicked
            .is_some_and(|clicked| clicked.elapsed() < FOLLOWS_CLICK)
            || bot_browser::is_bot_paused(&page.account, &page.job.0)
    };
    if let (true, Ok(url), Ok(view)) = (led, open::web_address(address), AgentPage::open(app, tab))
    {
        // Chromium is still in the middle of asking, so the page moves on a moment later.
        tauri::async_runtime::spawn(async move { view.navigate(&url) });
    }
}

/// Answers a dialog a Bot's page opened, since the page does nothing until then. Leaving a page is
/// accepted. A question the page asks is declined.
pub(crate) fn answer_dialog(app: &AppHandle, tab: &str) {
    if !is_bot_page(tab) {
        return;
    }
    let Ok(view) = AgentPage::open(app, tab) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let leaving = view
            .held_dialog()
            .await
            .is_some_and(|dialog| dialog["kind"] == "beforeunload");
        view.answer_dialog(leaving, None).await;
    });
}

#[cfg(test)]
mod tests;

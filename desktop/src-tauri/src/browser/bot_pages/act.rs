//! Scrolling, waiting on, clicking and writing on a Bot's page.

use std::time::{Duration, Instant};

use crate::agents::run_control::tool_policy::RunFacts;
use misty_agents::tools::PageStep;
use misty_cef::bot_click_lock::{
    BotClickLock, BotInteractionKind, ClickLockDecision, ClickLockViolation, ClickTarget,
};
use misty_cef::bot_network_lock::BotNetworkPolicy;
use misty_cef::CefBrowserManager;
use serde_json::{json, Value};
use tauri::AppHandle;

use super::{
    about, check, links, page_of, pages, ready, sign_in, site_of, with, BotPage, Step, CLOSED,
};
use crate::browser::agent_pages::page::input::Click;
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::agent_pages::page_agent::act::{self, acting_run, Hand, Pays};
use crate::browser::agent_pages::page_agent::{call, steps};
use crate::browser::bot_browser;

const MOST_SCROLL: f64 = 20_000.0;
const LONGEST_WAIT: u64 = 20_000;
const USUAL_WAIT: u64 = 10_000;

pub(super) async fn scroll(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let delta = how_far(&step.arguments)?;
    let (view, page) = match ready(app, step).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let target = ClickTarget {
        action: Some(BotInteractionKind::Scroll),
        ..ClickTarget::default()
    };
    record(&view, &target)?;
    let moved = scrolled(&view, delta).await?;
    if let Some(answer) = check(app, step, &view, &page).await? {
        return Ok(answer);
    }
    links::remember(step, &view).await;
    let mut answer = about(&view);
    for field in SCROLLED {
        answer[field] = moved[field].clone();
    }
    Ok(answer)
}

/// What scrolling a page answers with.
pub(in crate::browser) const SCROLLED: [&str; 3] = ["scrolled", "atStart", "atEnd"];

pub(in crate::browser) fn how_far(arguments: &Value) -> Result<f64, String> {
    arguments["deltaY"]
        .as_f64()
        .filter(|delta| *delta != 0.0)
        .map(|delta| delta.clamp(-MOST_SCROLL, MOST_SCROLL))
        .ok_or_else(|| {
            "Say how far to scroll with deltaY, in pixels. Less than zero goes up.".to_owned()
        })
}

pub(in crate::browser) async fn scrolled(view: &AgentPage, delta: f64) -> Result<Value, String> {
    call(view, "scroll", json!({ "deltaY": delta })).await
}

pub(in crate::browser) fn how_long(arguments: &Value) -> Duration {
    let most = arguments["timeoutMs"]
        .as_u64()
        .unwrap_or(USUAL_WAIT)
        .clamp(100, LONGEST_WAIT);
    Duration::from_millis(most)
}

pub(super) async fn wait(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (tab, page) = page_of(step)?;
    let view = AgentPage::open(app, &tab).map_err(|_| CLOSED.to_owned())?;
    let (started, most) = (Instant::now(), how_long(&step.arguments));
    loop {
        // Nothing is asked of the page before it is known not to be a sign-in page.
        let readable = match check(app, step, &view, &page).await {
            Ok(Some(answer)) => return Ok(answer),
            Ok(None) => true,
            Err(why) if why == sign_in::STILL_LOADING => false,
            Err(why) => return Err(why),
        };
        let met = readable && steps::arrived(&view, &step.arguments).await?;
        let waited = started.elapsed();
        if met || waited >= most {
            let mut answer = if readable {
                links::remember(step, &view).await;
                about(&view)
            } else {
                let url = view.url().map_err(|_| CLOSED.to_owned())?;
                json!({ "tabId": tab, "url": sign_in::clean(&url).to_string(), "title": "" })
            };
            answer["met"] = json!(met);
            answer["waitedMs"] = json!(u64::try_from(waited.as_millis()).unwrap_or(u64::MAX));
            return Ok(answer);
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// The click lock, and where the Bot may be, for one step on one of its pages.
struct BotHand<'a> {
    step: &'a Step,
    page: &'a BotPage,
    facts: RunFacts,
}

impl BotHand<'_> {
    fn policy(&self, view: &AgentPage) -> Result<BotNetworkPolicy, String> {
        let chromium = CefBrowserManager::global().ok_or(CLOSED)?;
        let policy = chromium
            .bot_network_lock
            .get_policy(view.id())
            .ok_or(CLOSED)?;
        Ok(with_clicks(policy, self.step))
    }
}

impl Hand for BotHand<'_> {
    fn facts(&self) -> &RunFacts {
        &self.facts
    }

    fn pays(&self) -> Pays<'_> {
        Pays::Never
    }

    fn may(&self, view: &AgentPage, targets: &[ClickTarget]) -> Result<(), String> {
        super::refuse_while_taken(self.step)?;
        let url = view.url().map_err(|_| CLOSED.to_owned())?;
        if self.page.open_web {
            return Err(
                "A Bot can't click or write on the open web. Open the link's address with browser_open instead."
                    .to_owned(),
            );
        }
        if site_of(&self.step.sites, &url).is_none() {
            return Err("This page isn't one of this Bot's websites anymore.".to_owned());
        }
        may_click(&self.policy(view)?, url.as_str(), targets)
    }

    fn touches(&self, view: &AgentPage, targets: &[ClickTarget]) -> Result<(), String> {
        let policy = self.policy(view)?;
        CefBrowserManager::global()
            .ok_or(CLOSED)?
            .bot_network_lock
            .register_tab(view.id(), policy);
        for target in targets {
            record(view, target)?;
        }
        if let Some(page) = pages().open.get_mut(view.id()) {
            page.clicked = Some(Instant::now());
        }
        Ok(())
    }
}

/// What a step does to a page.
pub(in crate::browser) enum Touch {
    Click,
    Write,
    Step(PageStep),
}

impl Touch {
    /// Does it, under what `hand` allows.
    pub(in crate::browser) async fn done(
        &self,
        view: &AgentPage,
        hand: &dyn Hand,
        args: &Value,
    ) -> Result<Value, String> {
        match self {
            Self::Click => act::click(view, hand, args, Click::Once).await,
            Self::Write => act::write(view, hand, args).await,
            Self::Step(step) => steps::touch(view, hand, *step, args).await,
        }
    }
}

/// Does one step to what a page shows.
pub(super) async fn touch(app: &AppHandle, step: &Step, what: Touch) -> Result<Value, String> {
    let (view, page) = match ready(app, step).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let hand = BotHand {
        step,
        page: &page,
        facts: acting_run(app, &step.job_id, &step.account).await?,
    };
    let done = what.done(&view, &hand, &step.arguments).await?;
    if let Some(answer) = check(app, step, &view, &page).await? {
        return Ok(answer);
    }
    links::remember(step, &view).await;
    Ok(with(about(&view), done))
}

/// One of the newer steps, on a page the Bot has open.
pub(super) async fn more(app: &AppHandle, step: &Step, action: PageStep) -> Result<Value, String> {
    if let PageStep::Back | PageStep::Forward | PageStep::Reload = action {
        return super::open::again(app, step, action).await;
    }
    if !steps::looks(action) {
        return touch(app, step, Touch::Step(action)).await;
    }
    let (view, page) = match ready(app, step).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let found = steps::look(&view, action, &step.arguments).await?;
    if let Some(answer) = check(app, step, &view, &page).await? {
        return Ok(answer);
    }
    links::remember(step, &view).await;
    Ok(with(about(&view), found))
}

/// Clicking follows the owner's choice as the step brings it, without forgetting that the page was
/// already touched.
fn with_clicks(policy: BotNetworkPolicy, step: &Step) -> BotNetworkPolicy {
    let clicks: Vec<String> = step
        .sites
        .iter()
        .filter(|site| site.click_allowed)
        .filter_map(|site| bot_browser::normalize_origin(&site.origin).ok())
        .map(|(_, host)| host)
        .collect();
    policy.with_per_site_click(clicks, Vec::new())
}

/// Whether the click lock allows a click on everything the click would reach.
pub(super) fn may_click(
    policy: &BotNetworkPolicy,
    page: &str,
    targets: &[ClickTarget],
) -> Result<(), String> {
    if targets.is_empty() {
        return Err("The page gave no usable answer.".to_owned());
    }
    targets
        .iter()
        .try_for_each(|target| answer_to(BotClickLock.evaluate(policy, page, target)))
}

/// Asks the click lock once more and marks the page as touched, which narrows what it may send.
fn record(view: &AgentPage, target: &ClickTarget) -> Result<(), String> {
    let chromium = CefBrowserManager::global().ok_or(CLOSED)?;
    let page = view.url().map_err(|_| CLOSED.to_owned())?;
    answer_to(chromium.check_bot_click(view.id(), page.as_str(), target))
}

fn answer_to(decision: ClickLockDecision) -> Result<(), String> {
    let ClickLockDecision::Deny { violation, .. } = decision else {
        return Ok(());
    };
    Err(match violation {
        ClickLockViolation::LookOnlyMode | ClickLockViolation::SiteClickNotOptedIn => {
            "This Bot may only look at this website. Its owner can allow clicking there."
        }
        ClickLockViolation::UnknownScreenCoordinates => {
            "Name what to click with a ref from browser_snapshot, or a CSS selector."
        }
        ClickLockViolation::FilePickerBanned => "A Bot can't choose files on a website.",
        ClickLockViolation::SensitiveFieldBanned => {
            "A Bot can't use a field for a password, a code or a payment."
        }
        ClickLockViolation::FormSubmitBanned => {
            "A Bot can't send a form. Ask the owner to do this step."
        }
        ClickLockViolation::BannedActionLabel => {
            "A Bot can't click this: it could send, buy, delete, publish or start something, or sign out. Ask the owner to do this step."
        }
    }
    .to_owned())
}

//! Scrolling, waiting on, and clicking a Bot's page.

use std::time::{Duration, Instant};

use misty_cef::bot_click_lock::{
    BotClickLock, BotInteractionKind, ClickLockDecision, ClickLockViolation, ClickTarget,
};
use misty_cef::bot_network_lock::BotNetworkPolicy;
use misty_cef::CefBrowserManager;
use serde_json::{json, Value};
use tauri::AppHandle;

use super::read::ask;
use super::{about, check, links, page_of, pages, ready, sign_in, Step, CLOSED};
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::agent_pages::page_agent::call;
use crate::browser::bot_browser;

const MOST_SCROLL: f64 = 20_000.0;
const LONGEST_WAIT: u64 = 20_000;
const USUAL_WAIT: u64 = 10_000;

const SCROLL: &str = r#"
const page = document.scrollingElement ?? document.documentElement;
let target = page;
if (page.scrollHeight <= innerHeight + 4) {
    let most = 0;
    for (const el of [...document.querySelectorAll("*")].slice(0, 5000)) {
        if (el.scrollHeight <= el.clientHeight + 4) continue;
        if (!/auto|scroll|overlay/.test(getComputedStyle(el).overflowY)) continue;
        const size = el.clientWidth * el.clientHeight;
        if (size > most) { most = size; target = el; }
    }
}
const before = target.scrollTop;
target.scrollBy({ top: args.deltaY, behavior: "instant" });
await new Promise((resolve) => setTimeout(resolve, 300));
const tall = target === page ? innerHeight : target.clientHeight;
return JSON.stringify({
    ok: true,
    scrolled: Math.round(target.scrollTop - before),
    atStart: target.scrollTop <= 1,
    atEnd: target.scrollTop + tall >= target.scrollHeight - 2,
});
"#;

const SHOWS: &str = r#"
let el = null;
try { el = pick(args.selector); } catch { return JSON.stringify({ ok: false, error: "That isn't a CSS selector or a ref from a snapshot." }); }
const box = el?.getBoundingClientRect();
return JSON.stringify({ ok: true, shows: !!box && box.width > 0 && box.height > 0 });
"#;

/// Says what an element is, with everything that says what a click on it would do: the element, the
/// control it belongs to, and the field a label stands for.
const DESCRIBE: &str = r#"
const word = (value) => (typeof value === "string" && value.trim() ? value.trim().slice(0, 300) : null);
const labels = (el) => (el.getAttribute("aria-labelledby") ?? "").split(/\s+/).filter(Boolean).map((id) => document.getElementById(id)?.textContent ?? "").join(" ");
// What a web component shows is in a tree of its own.
const inner = (el) => [...(el.shadowRoot?.children ?? [])].map((part) => (/^(style|link|script)$/i.test(part.tagName) ? "" : (part.innerText ?? ""))).join(" ");
const describe = (el) => {
    const pictures = [...el.querySelectorAll("img[alt], svg title")].slice(0, 5).map((image) => image.getAttribute("alt") ?? image.textContent).join(" ");
    const button = el.tagName === "INPUT" && /^(button|submit|reset|image)$/i.test(el.type);
    const form = el.form ?? el.closest("form");
    const link = el.closest("a[href], area[href]");
    return {
        action: "click",
        tag: el.tagName.toLowerCase(),
        inputType: word(el.getAttribute("type")),
        role: word(el.getAttribute("role")),
        text: [el.innerText ?? el.textContent ?? "", inner(el), button ? el.value : "", pictures, el.getAttribute("alt") ?? ""].join(" ").replace(/\s+/g, " ").trim().slice(0, 2000),
        ariaLabel: word([el.getAttribute("aria-label") ?? "", labels(el)].join(" ")),
        title: word(el.getAttribute("title")),
        name: word(el.getAttribute("name")),
        id: word(el.id),
        placeholder: word(el.getAttribute("placeholder")),
        autocomplete: word(el.getAttribute("autocomplete")),
        href: link ? String(link.href?.baseVal ?? link.href) : null,
        formAction: form ? String(el.formAction || form.action || "") : null,
        insideForm: !!form,
        isFormSubmit: !!form && (el.type === "submit" || el.type === "image"),
        hasElementIdentity: true,
    };
};
const involved = (el) => {
    const found = [el];
    const control = el.closest("a[href], area[href], button, input, select, textarea, summary, label, [role=button], [role=link], [role=menuitem], [role=tab], [role=checkbox], [onclick]");
    if (control && !found.includes(control)) found.push(control);
    const field = el.closest("label")?.control;
    if (field && !found.includes(field)) found.push(field);
    for (let root = el.getRootNode(); root instanceof ShadowRoot; root = root.host.getRootNode()) found.push(root.host);
    return found.map(describe);
};
"#;

const CHOOSE: &str = r#"
let el = null;
try { el = pick(args.selector); } catch { return JSON.stringify({ ok: false, error: "That isn't a CSS selector or a ref from a snapshot." }); }
if (!el) return JSON.stringify({ ok: false, error: "Nothing on the page matches that selector." });
const box = el.getBoundingClientRect();
if (!(box.width > 0 && box.height > 0)) return JSON.stringify({ ok: false, error: "That isn't visible on the page." });
if (el.closest("[disabled], [aria-disabled=true], [inert]")) return JSON.stringify({ ok: false, error: "That is turned off on the page." });
const targets = involved(el);
globalThis.__mistyBotClick = { token: args.token, el, was: JSON.stringify(targets) };
return JSON.stringify({ ok: true, targets });
"#;

/// Clicks what was described, if it is still the same. The click comes just after the answer, since it
/// may take the page away.
const CLICK: &str = r#"
const chosen = globalThis.__mistyBotClick;
globalThis.__mistyBotClick = undefined;
if (!chosen || chosen.token !== args.token || !chosen.el.isConnected || JSON.stringify(involved(chosen.el)) !== chosen.was) {
    return JSON.stringify({ ok: false, error: "The page changed before the click. Look at it again." });
}
chosen.el.scrollIntoView({ block: "center", behavior: "instant" });
const press = () => {
    // Drawings have no click of their own.
    if (typeof chosen.el.click === "function") chosen.el.click();
    else chosen.el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, composed: true, view: window }));
};
setTimeout(press, 0);
return JSON.stringify({ ok: true });
"#;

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
    ask(view, json!({ "deltaY": delta }), SCROLL).await
}

pub(in crate::browser) fn how_long(arguments: &Value) -> Duration {
    let most = arguments["timeoutMs"]
        .as_u64()
        .unwrap_or(USUAL_WAIT)
        .clamp(100, LONGEST_WAIT);
    Duration::from_millis(most)
}

/// Whether the page has loaded, or shows what was named.
pub(in crate::browser) async fn shows(view: &AgentPage, selector: &str) -> Result<bool, String> {
    if selector.is_empty() {
        let found = view
            .evaluate(
                "({ ready: document.readyState === 'interactive' || document.readyState === 'complete', challenge: Boolean(document.querySelector('#challenge-running, #cf-challenge-running')) })"
                    .to_owned(),
            )
            .await
            .unwrap_or_default();
        return Ok(found["ready"] == true && found["challenge"] != true);
    }
    Ok(ask(view, json!({ "selector": selector }), SHOWS).await?["shows"] == true)
}

pub(super) async fn wait(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let (tab, page) = page_of(step)?;
    let view = AgentPage::open(app, &tab).map_err(|_| CLOSED.to_owned())?;
    let selector = step.text("selector");
    let (started, most) = (Instant::now(), how_long(&step.arguments));
    loop {
        // Nothing is asked of the page before it is known not to be a sign-in page.
        let readable = match check(app, step, &view, &page).await {
            Ok(Some(answer)) => return Ok(answer),
            Ok(None) => true,
            Err(why) if why == sign_in::STILL_LOADING => false,
            Err(why) => return Err(why),
        };
        let met = readable && shows(&view, selector).await?;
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

pub(super) async fn click(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let selector = step.text("selector");
    if selector.is_empty() {
        return Err(
            "Say what to click with selector: a ref from browser_snapshot, or a CSS selector."
                .to_owned(),
        );
    }
    let (view, page) = match ready(app, step).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    if page.open_web {
        return Err(
            "A Bot can't click on the open web. Open the link's address with browser_open instead."
                .to_owned(),
        );
    }
    let token = uuid::Uuid::new_v4().to_string();
    let args = json!({ "selector": selector, "token": token });
    let found = ask(&view, args.clone(), &format!("{DESCRIBE}\n{CHOOSE}")).await?;
    let targets: Vec<ClickTarget> = serde_json::from_value(found["targets"].clone())
        .map_err(|_| "The page gave no usable answer.".to_owned())?;
    let chromium = CefBrowserManager::global().ok_or(CLOSED)?;
    let policy = chromium
        .bot_network_lock
        .get_policy(view.id())
        .ok_or(CLOSED)?;
    let policy = with_clicks(policy, step);
    may_click(&policy, view.url().map_err(|_| CLOSED)?.as_str(), &targets)?;
    chromium.bot_network_lock.register_tab(view.id(), policy);
    // Something on the page may have changed since it was checked.
    if let Some(answer) = check(app, step, &view, &page).await? {
        return Ok(answer);
    }
    for target in &targets {
        record(&view, target)?;
    }
    if let Some(page) = pages().open.get_mut(view.id()) {
        page.clicked = Some(Instant::now());
    }
    ask(&view, args, &format!("{DESCRIBE}\n{CLICK}")).await?;
    settled(&view).await;
    if let Some(answer) = check(app, step, &view, &page).await? {
        return Ok(answer);
    }
    links::remember(step, &view).await;
    let mut answer = about(&view);
    answer["clicked"] = json!(label(step, &targets));
    Ok(answer)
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

/// Gives the page time to do what the click asked for, which may be opening another page.
pub(in crate::browser) async fn settled(view: &AgentPage) {
    let started = Instant::now();
    tokio::time::sleep(Duration::from_millis(350)).await;
    while started.elapsed() < Duration::from_secs(10) {
        let found = view
            .evaluate("({ ready: document.readyState === 'interactive' || document.readyState === 'complete' })".to_owned())
            .await
            .unwrap_or_default();
        if found["ready"] == true {
            tokio::time::sleep(Duration::from_millis(250)).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

fn label(step: &Step, targets: &[ClickTarget]) -> String {
    let shown = targets.iter().find_map(|target| {
        [Some(target.text.as_str()), target.aria_label.as_deref()]
            .into_iter()
            .flatten()
            .find(|text| !text.is_empty())
    });
    shown
        .unwrap_or_else(|| step.text("label"))
        .chars()
        .take(120)
        .collect()
}

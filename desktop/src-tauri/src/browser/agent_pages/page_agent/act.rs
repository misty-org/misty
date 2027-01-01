//! What an agent does to a page itself: a click, writing in a field, and a key. Chats and Bots both come
//! here, so what sends, deletes, publishes or pays is stopped the same way for both.
//!
//! The page is looked at twice. What it says first is what the person is asked about, and right before
//! the touch it has to be the same still, in the same place.

use misty_agents::permits::person::{Line, PermitFile, Spend};
use misty_cef::bot_click_lock::ClickTarget;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

use super::{call, call_about};
use crate::agents::run_control::{tool_gate, tool_policy::RunFacts};
use crate::browser::agent_pages::{
    action_confirm as confirm, cursor,
    page::{dialogs, input::Click, AgentPage},
};

const CHANGED: &str = "The page changed before this step. Look at it again.";

/// Whoever uses the page, with what holds for them alone.
pub(in crate::browser) trait Hand: Sync {
    /// Who a question is asked for.
    fn facts(&self) -> &RunFacts;
    /// Whether the run may touch these on the page it is on now.
    fn may(&self, view: &AgentPage, targets: &[ClickTarget]) -> Result<(), String>;
    /// How this run may pay.
    fn pays(&self) -> Pays<'_>;
    /// Told right before the page is touched.
    fn touches(&self, view: &AgentPage, targets: &[ClickTarget]) -> Result<(), String>;
}

/// How a run may pay for something on a page.
pub(in crate::browser) enum Pays<'a> {
    /// A Bot pays for nothing.
    Never,
    /// The person is asked each time.
    Asks,
    /// By itself up to what the person's permit says for these agents. Above that it asks.
    Within(&'a Line),
}

/// The run a step belongs to, when it may change anything.
pub(in crate::browser) async fn acting_run(
    app: &AppHandle,
    run_id: &str,
    account: &str,
) -> Result<RunFacts, String> {
    let mut facts = tool_gate::facts_of_run(app, run_id).await;
    if facts.planning {
        return Err("This chat only plans now, so nothing is clicked or written.".to_owned());
    }
    if facts.account.is_empty() {
        account.clone_into(&mut facts.account);
    }
    Ok(facts)
}

#[derive(Debug, Clone, Deserialize)]
struct Total {
    cents: u64,
    currency: String,
    /// It may be charged again later, which no limit covers.
    repeats: bool,
}

/// Money taken from the month's limit for a step. It goes back unless the step is done.
#[must_use]
struct Spent(Option<String>);

impl Spent {
    const NOTHING: Self = Self(None);

    fn done(mut self) {
        self.0 = None;
    }
}

impl Drop for Spent {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            if let Err(error) = PermitFile::default().refund(&id) {
                eprintln!("misty: money that wasn't spent still counts as spent: {error}");
            }
        }
    }
}

/// What the page script found out about a control (`prepareClick` and `prepareType` in `page-script/act.ts`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    /// What the control is called, and how a question names it.
    name: String,
    control: String,
    /// What the step would do: one of `confirm::KINDS`, or nothing.
    kind: String,
    /// Nothing on the page tells what the control does.
    unclear: bool,
    /// What a payment comes to, where the page plainly says it.
    #[serde(default)]
    total: Option<Total>,
    /// Everything the answer above rests on. It differs as soon as any of that does.
    seal: String,
    targets: Vec<ClickTarget>,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    /// What a field is called, in every way it can be.
    #[serde(default)]
    called: Vec<String>,
}

async fn look(view: &AgentPage, operation: &str, args: &Value) -> Result<Found, String> {
    let found = call_about(view, operation, args.clone()).await?;
    serde_json::from_value(found).map_err(|_| "The page gave no usable answer.".to_owned())
}

/// How a step names a control: a ref or a CSS selector, a label, or both.
fn names(args: &Value) -> Value {
    let given = |name: &str| {
        args[name]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    json!({ "selector": given("selector"), "label": given("label") })
}

/// How a step names what it is about, which it has to.
pub(super) fn named(args: &Value) -> Result<Value, String> {
    let args = names(args);
    if args["selector"].is_null() && args["label"].is_null() {
        return Err(
            "Say which element with selector (a ref from browser_snapshot, or a CSS selector) or label."
                .to_owned(),
        );
    }
    Ok(args)
}

/// Clicks a control and says what it is called, and what the page asked about it.
pub(in crate::browser) async fn click(
    view: &AgentPage,
    hand: &dyn Hand,
    args: &Value,
    how: Click,
) -> Result<Value, String> {
    let args = named(args)?;
    let found = look(view, "prepareClick", &args).await?;
    hand.may(view, &found.targets)?;
    let origin = confirm::page_origin(view);
    let spent = agree(view, hand, &args, &found).await?;

    let (x, y) = on_window(view, &args, &found).await?;
    view.run(cursor::move_script(x, y, true));
    // The pointer comes first, since a page may change under it.
    view.move_mouse(x, y).await?;
    tokio::time::sleep(cursor::glide_wait()).await;
    let now = look(view, "prepareClick", &args).await?;
    if now.seal != found.seal || confirm::page_origin(view) != origin {
        return Err(CHANGED.to_owned());
    }
    hand.may(view, &now.targets)?;
    let (x, y) = on_window(view, &args, &now).await?;
    hand.touches(view, &now.targets)?;
    dialogs::take(view.id());
    view.run(cursor::click_script(x, y));
    spent.done();
    view.click(x, y, how).await?;
    Ok(after(view, json!({ "clicked": found.name })).await)
}

async fn on_window(view: &AgentPage, args: &Value, found: &Found) -> Result<(f64, f64), String> {
    place(view, args, (found.x, found.y)).await
}

/// A point that the page script found, as a point of the page's view.
async fn place(view: &AgentPage, args: &Value, point: (f64, f64)) -> Result<(f64, f64), String> {
    let Some(frame) = frame_of(view, args) else {
        return Ok(point);
    };
    // The page around the frame says where the frame is, so the script has to be there too.
    call(view, "waitCheck", json!({})).await?;
    view.from_frame(frame, point).await
}

/// Holds the pointer over something, so that what opens under it opens.
pub(super) async fn hover(
    view: &AgentPage,
    hand: &dyn Hand,
    args: &Value,
) -> Result<Value, String> {
    let args = named(args)?;
    let found = pointed(view, "point", &args).await?;
    hand.may(view, &found.targets)?;
    let (x, y) = place(view, &args, (found.x, found.y)).await?;
    view.run(cursor::move_script(x, y, false));
    hand.touches(view, &found.targets)?;
    view.move_mouse(x, y).await?;
    Ok(after(view, json!({ "pointed": found.name })).await)
}

/// Puts the cursor in a field, or selects what it holds.
pub(super) async fn place_cursor(
    view: &AgentPage,
    hand: &dyn Hand,
    args: &Value,
    operation: &str,
) -> Result<Value, String> {
    let args = named(args)?;
    let found = pointed(view, "point", &args).await?;
    hand.may(view, &found.targets)?;
    hand.touches(view, &found.targets)?;
    let done = call_about(view, operation, args).await?;
    Ok(json!({ "element": done["name"] }))
}

/// Writing in a field is another step than choosing from a list.
pub(super) async fn refuse_all_but_lists(view: &AgentPage, args: &Value) -> Result<(), String> {
    let found = look(view, "prepareType", &named(args)?).await?;
    if found.targets.iter().any(|target| target.tag == "select") {
        return Ok(());
    }
    Err("That isn't a list a browser knows. Open it with browser_click, take a snapshot, and click the option.".to_owned())
}

/// What the page script says about a place that is only pointed at.
#[derive(Deserialize)]
struct Pointed {
    name: String,
    targets: Vec<ClickTarget>,
    x: f64,
    y: f64,
}

async fn pointed(view: &AgentPage, operation: &str, args: &Value) -> Result<Pointed, String> {
    let found = call_about(view, operation, args.clone()).await?;
    serde_json::from_value(found).map_err(|_| "The page gave no usable answer.".to_owned())
}

/// Drags one element onto another. Both are judged like a click on them, since a drop can send or delete too.
pub(super) async fn drag(view: &AgentPage, hand: &dyn Hand, args: &Value) -> Result<Value, String> {
    let from = json!({ "selector": args["selector"] });
    let to = json!({ "selector": args["toSelector"] });
    let origin = confirm::page_origin(view);
    for args in [&from, &to] {
        let found = look(view, "prepareClick", args).await?;
        hand.may(view, &found.targets)?;
        agree(view, hand, args, &found).await?.done();
    }
    // Looking at one may scroll the other away, so both places are taken again, without scrolling between them.
    let end = look(view, "prepareClick", &to).await?;
    let start = look(view, "prepareClick", &from).await?;
    let again = look(view, "prepareClick", &to).await?;
    if (again.x, again.y) != (end.x, end.y) {
        return Err(
            "Both don't fit on the page's view at once. Make it larger with browser_emulate."
                .to_owned(),
        );
    }
    if confirm::page_origin(view) != origin {
        return Err(CHANGED.to_owned());
    }
    let start_at = on_window(view, &from, &start).await?;
    let end_at = on_window(view, &to, &again).await?;
    view.run(cursor::move_script(start_at.0, start_at.1, true));
    view.move_mouse(start_at.0, start_at.1).await?;
    hand.touches(view, &start.targets)?;
    dialogs::take(view.id());
    view.run(cursor::move_script(end_at.0, end_at.1, false));
    view.drag(start_at, end_at).await?;
    Ok(after(view, json!({ "dragged": start.name, "onto": again.name })).await)
}

/// Uses the mouse at a point. A press is judged by what lies there.
pub(super) async fn mouse(
    view: &AgentPage,
    hand: &dyn Hand,
    args: &Value,
) -> Result<Value, String> {
    let number = |name: &str| args[name].as_f64().filter(|number| number.is_finite());
    let (Some(x), Some(y)) = (number("x"), number("y")) else {
        return Err("Say where with x and y, in the pixels of the page's view.".to_owned());
    };
    let button = args["button"].as_str().unwrap_or("left");
    let op = args["op"].as_str().unwrap_or("");
    let mut done = json!({ "x": x, "y": y });
    if matches!(op, "down" | "click") {
        let at = json!({ "x": x, "y": y });
        let origin = confirm::page_origin(view);
        let found = look(view, "prepareAt", &at).await?;
        hand.may(view, &found.targets)?;
        let spent = agree(view, hand, &at, &found).await?;
        view.run(cursor::move_script(x, y, true));
        view.move_mouse(x, y).await?;
        let now = look(view, "prepareAt", &at).await?;
        if now.seal != found.seal || confirm::page_origin(view) != origin {
            return Err(CHANGED.to_owned());
        }
        hand.touches(view, &now.targets)?;
        dialogs::take(view.id());
        view.run(cursor::click_script(x, y));
        spent.done();
        view.button((x, y), button, true).await?;
        if op == "click" {
            view.button((x, y), button, false).await?;
        }
        done["clicked"] = json!(found.name);
    } else {
        hand.may(view, &[])?;
        match op {
            "move" => {
                view.run(cursor::move_script(x, y, false));
                view.move_mouse(x, y).await?;
            }
            "up" => view.button((x, y), button, false).await?,
            "wheel" => {
                let turn = (
                    number("deltaX").unwrap_or(0.0),
                    number("deltaY").unwrap_or(0.0),
                );
                view.wheel((x, y), turn).await?;
            }
            _ => return Err("Say what to do with op: move, down, up, click or wheel.".to_owned()),
        }
    }
    Ok(after(view, done).await)
}

/// Puts text where the cursor is, beside what the field holds.
pub(super) async fn insert(
    view: &AgentPage,
    hand: &dyn Hand,
    args: &Value,
) -> Result<Value, String> {
    let text = args["text"].as_str().unwrap_or("");
    if text.is_empty() {
        return Err("Say what to write with text.".to_owned());
    }
    let found = look(view, "prepareInsert", &json!({})).await?;
    refuse_secrets(&found)?;
    hand.may(view, &found.targets)?;
    hand.touches(view, &found.targets)?;
    // Still the same field, which has the focus.
    call(view, "write", json!({ "seal": found.seal })).await?;
    view.insert(text).await?;
    Ok(after(view, json!({ "typed": found.name })).await)
}

/// Waits for what a step set off, which may be another page, and adds what the page asked meanwhile.
pub(super) async fn after(view: &AgentPage, mut done: Value) -> Value {
    let started = Instant::now();
    tokio::time::sleep(Duration::from_millis(350)).await;
    while started.elapsed() < Duration::from_secs(10) {
        let settled = call(view, "settle", json!({ "quietMs": 250 }))
            .await
            .is_ok();
        let page = call(view, "waitCheck", json!({})).await.unwrap_or_default();
        if settled && page["ready"] == true {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    if let Some(words) = dialogs::take(view.id()) {
        done["message"] = json!(format!(
            "{words} Tell the person if they have to do this step. To answer the next one another way, say so first with browser_dialog."
        ));
    }
    done
}

fn frame_of(view: &AgentPage, args: &Value) -> Option<u64> {
    super::frames::frame_of(view.id(), args["selector"].as_str()?).map(|(frame, _)| frame)
}

/// Writes in a field, or presses a key there, or one after the other. Says what the field holds then.
pub(in crate::browser) async fn write(
    view: &AgentPage,
    hand: &dyn Hand,
    args: &Value,
) -> Result<Value, String> {
    let text = args["text"].as_str();
    let key = args["key"].as_str().filter(|key| !key.is_empty());
    let mut args = names(args);
    let mut done = json!({});
    if let Some(text) = text {
        if args["selector"].is_null() && args["label"].is_null() {
            return Err(
                "Say which field to write in, with a ref from browser_snapshot.".to_owned(),
            );
        }
        let found = look(view, "prepareType", &args).await?;
        refuse_secrets(&found)?;
        hand.may(view, &found.targets)?;
        hand.touches(view, &found.targets)?;
        args["text"] = json!(text);
        args["seal"] = json!(found.seal);
        let written = call_about(view, "write", args.clone()).await?;
        done = json!({ "typed": found.name, "value": written["value"] });
        args["text"] = Value::Null;
    }
    let Some(key) = key else {
        return match text {
            Some(_) => Ok(after(view, done).await),
            None => Err("Say what to write with text, or which key to press with key.".to_owned()),
        };
    };
    args["key"] = json!(key);
    let found = look(view, "prepareType", &args).await?;
    refuse_secrets(&found)?;
    hand.may(view, &found.targets)?;
    let origin = confirm::page_origin(view);
    let spent = agree(view, hand, &args, &found).await?;
    if confirm::page_origin(view) != origin {
        return Err(CHANGED.to_owned());
    }
    // Puts the focus there, if it is the same still.
    args["seal"] = json!(found.seal);
    call_about(view, "write", args).await?;
    hand.may(view, &found.targets)?;
    hand.touches(view, &found.targets)?;
    dialogs::take(view.id());
    spent.done();
    view.press(key).await?;
    done["pressed"] = json!(key);
    Ok(after(view, done).await)
}

fn refuse_secrets(found: &Found) -> Result<(), String> {
    let secret = found
        .called
        .iter()
        .any(|name| misty_core::safety::names::is_sensitive_field(name));
    if secret {
        return Err(
            "This field is for a password, a code or a payment. The person fills it in themselves."
                .to_owned(),
        );
    }
    Ok(())
}

/// What a step has to wait for before it may go on.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    Ask(&'static str),
    Nothing,
}

/// Paying, sending, deleting and publishing are asked about. The person can settle all of those but paying for exactly
/// this website in Full access, and their permit says what may be bought without asking. A control that says nothing of itself is asked about in every
/// other mode, and a kind that Misty doesn't know in all of them.
fn stop(kind: &str, unclear: bool, asks_rest: bool, settled: bool) -> Stop {
    match confirm::KINDS.into_iter().find(|known| *known == kind) {
        Some(kind) if settled && kind != "payment" => Stop::Nothing,
        Some(kind) => Stop::Ask(kind),
        None if !kind.is_empty() || (unclear && asks_rest) => Stop::Ask(confirm::OTHER_KIND),
        None => Stop::Nothing,
    }
}

/// Asks the person about a step that does something for others, and goes on only with a yes.
async fn agree(
    view: &AgentPage,
    hand: &dyn Hand,
    args: &Value,
    found: &Found,
) -> Result<Spent, String> {
    let pays = found.kind == "payment";
    if pays && matches!(hand.pays(), Pays::Never) {
        return Err("This could pay or buy something, which a Bot never does. Ask the person to do this step.".to_owned());
    }
    let policy = policy(view, hand.facts());
    // What is in a frame belongs to another website than the page, so no answer is kept for it.
    let inside = frame_of(view, args).map(|frame| view.frame_host(frame).unwrap_or_default());
    let origin = match inside {
        Some(_) => String::new(),
        None => confirm::page_origin(view),
    };
    let settled = confirm::granted(policy.grant_set.as_ref(), &origin, &found.kind);
    let kind = match stop(&found.kind, found.unclear, policy.ask_rest, settled) {
        Stop::Nothing => return Ok(Spent::NOTHING),
        Stop::Ask(kind) => kind,
    };
    let site = view
        .url()
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    if let (Pays::Within(line), Some(total), None) = (hand.pays(), &found.total, &inside) {
        if let Some(id) = within_limit(line, total, &site, view.url().ok()) {
            return Ok(Spent(Some(id)));
        }
    }
    let control = match inside {
        Some(host) if !host.is_empty() => format!("{} in a frame from {host}", found.control),
        Some(_) => format!("{} in a frame", found.control),
        None => found.control.clone(),
    };
    let control = match &found.total {
        Some(total) if pays => format!("{control}, for {}", in_words(total)),
        _ => control,
    };
    asked(view, hand.facts(), kind, &control, &site, &origin).await?;
    Ok(Spent::NOTHING)
}

/// Takes a purchase from what the person's permit lets agents spend, if it fits. What may be charged again, or is on a
/// page that isn't protected on its way, is always asked about.
fn within_limit(line: &Line, total: &Total, site: &str, url: Option<url::Url>) -> Option<String> {
    if total.repeats || url?.scheme() != "https" {
        return None;
    }
    match PermitFile::default().spend(line, total.cents, &total.currency, site) {
        Ok(Spend::Within(id)) => Some(id),
        Ok(Spend::Ask) => None,
        Err(error) => {
            eprintln!(
                "misty: the limit for purchases can't be read, so the person is asked: {error}"
            );
            None
        }
    }
}

fn in_words(total: &Total) -> String {
    let amount = format!(
        "{} {}.{:02}",
        total.currency,
        total.cents / 100,
        total.cents % 100
    );
    if total.repeats {
        format!("{amount}, which may be charged again later")
    } else {
        amount
    }
}

/// Asks the person about a step that no control on the page stands for, such as a script of the agent's own.
pub(in crate::browser) async fn agree_to(
    view: &AgentPage,
    facts: &RunFacts,
    kind: &str,
    what: &str,
) -> Result<(), String> {
    let site = view
        .url()
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    asked(view, facts, kind, what, &site, "").await
}

async fn asked(
    view: &AgentPage,
    facts: &RunFacts,
    kind: &str,
    control: &str,
    site: &str,
    origin: &str,
) -> Result<(), String> {
    let question = confirm::PageAsk {
        kind,
        control,
        site,
        origin,
    };
    match confirm::ask_about_page(view.app(), facts, question).await {
        confirm::Answer::Allowed => Ok(()),
        confirm::Answer::Refused => {
            Err("The person said no to this step. Don't try it another way.".to_owned())
        }
        confirm::Answer::Unanswered => Err(
            "The person didn't answer, so nothing was done. Tell them what you need and stop."
                .to_owned(),
        ),
    }
}

fn policy(view: &AgentPage, facts: &RunFacts) -> crate::browser::PagePolicy {
    let store = view
        .app()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let call = uuid::Uuid::new_v4().to_string();
    tool_gate::begin_active(&call, facts, tool_gate::PAGE_CLICK);
    let policy = tool_gate::page_policy(&store, Some(&call));
    tool_gate::end_active(&call);
    policy
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kinds are written once more in the page script, which is the only one that gives them.
    const SCRIPT: &str = include_str!("../../../../page-script/consequence.ts");

    #[test]
    fn the_page_script_gives_the_kinds_that_are_asked_about() {
        let listed = SCRIPT
            .split_once("const KINDS = [")
            .and_then(|(_, rest)| rest.split_once(']'))
            .map(|(list, _)| list)
            .unwrap();
        let given: Vec<&str> = listed
            .split(',')
            .map(|kind| kind.trim().trim_matches('"'))
            .collect();
        assert_eq!(given, confirm::KINDS);
    }

    #[test]
    fn paying_sending_deleting_and_publishing_ask_in_every_mode() {
        for asks_rest in [true, false] {
            for kind in ["send", "delete", "publish"] {
                assert_eq!(stop(kind, false, asks_rest, false), Stop::Ask(kind));
            }
            for settled in [true, false] {
                assert_eq!(
                    stop("payment", false, asks_rest, settled),
                    Stop::Ask("payment")
                );
            }
            assert_eq!(stop("", false, asks_rest, false), Stop::Nothing);
            assert_eq!(
                stop("something new", false, asks_rest, true),
                Stop::Ask(confirm::OTHER_KIND)
            );
        }
    }

    #[test]
    fn only_one_plain_purchase_on_a_protected_page_can_fit_the_limit() {
        let total = |repeats| Total {
            cents: 500,
            currency: "USD".to_owned(),
            repeats,
        };
        let line = Line::default();
        let url = |text: &str| url::Url::parse(text).ok();
        // The rest of it is the permit's, which has tests of its own.
        assert!(within_limit(&line, &total(true), "shop.test", url("https://shop.test")).is_none());
        assert!(within_limit(&line, &total(false), "shop.test", url("http://shop.test")).is_none());
        assert!(within_limit(&line, &total(false), "shop.test", None).is_none());
        assert_eq!(in_words(&total(false)), "USD 5.00");
    }

    #[test]
    fn a_control_that_says_nothing_is_asked_about_outside_full_access() {
        assert_eq!(stop("", true, true, false), Stop::Ask(confirm::OTHER_KIND));
        assert_eq!(stop("", true, false, false), Stop::Nothing);
    }

    #[test]
    fn fields_for_secrets_are_known_by_any_of_their_names() {
        let found = |called: &[&str]| Found {
            name: String::new(),
            control: String::new(),
            kind: String::new(),
            unclear: false,
            total: None,
            seal: String::new(),
            targets: Vec::new(),
            x: 0.0,
            y: 0.0,
            called: called.iter().map(|name| (*name).to_owned()).collect(),
        };
        assert!(refuse_secrets(&found(&["f1", "Card number"])).is_err());
        assert!(refuse_secrets(&found(&["otp"])).is_err());
        assert!(refuse_secrets(&found(&["title", "Subject"])).is_ok());
    }
}

//! What an agent does to a page itself: a click, writing in a field, and a key. Chats and Bots both come
//! here, so what sends, deletes, publishes or pays is stopped the same way for both.
//!
//! The page is looked at twice. What it says first is what the person is asked about, and right before
//! the touch it has to be the same still, in the same place.

use misty_cef::bot_click_lock::ClickTarget;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

use super::{call, call_about};
use crate::agents::run_control::{tool_gate, tool_policy::RunFacts};
use crate::browser::agent_pages::{
    action_confirm as confirm, cursor,
    page::{dialogs, AgentPage},
};

const CHANGED: &str = "The page changed before this step. Look at it again.";

/// Whoever uses the page, with what holds for them alone.
pub(in crate::browser) trait Hand: Sync {
    /// Who a question is asked for.
    fn facts(&self) -> &RunFacts;
    /// Whether the run may touch these on the page it is on now.
    fn may(&self, view: &AgentPage, targets: &[ClickTarget]) -> Result<(), String>;
    /// Told right before the page is touched.
    fn touches(&self, view: &AgentPage, targets: &[ClickTarget]) -> Result<(), String>;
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

/// Clicks a control and says what it is called, and what the page asked about it.
pub(in crate::browser) async fn click(
    view: &AgentPage,
    hand: &dyn Hand,
    args: &Value,
) -> Result<Value, String> {
    let args = names(args);
    if args["selector"].is_null() && args["label"].is_null() {
        return Err(
            "Say what to click with selector (a ref from browser_snapshot, or a CSS selector) or label."
                .to_owned(),
        );
    }
    let found = look(view, "prepareClick", &args).await?;
    hand.may(view, &found.targets)?;
    let origin = confirm::page_origin(view);
    agree(view, hand, &args, &found).await?;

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
    view.click(x, y).await?;
    Ok(after(view, json!({ "clicked": found.name })).await)
}

async fn on_window(view: &AgentPage, args: &Value, found: &Found) -> Result<(f64, f64), String> {
    let point = (found.x, found.y);
    let Some(frame) = frame_of(view, args) else {
        return Ok(point);
    };
    // The page around the frame says where the frame is, so the script has to be there too.
    call(view, "waitCheck", json!({})).await?;
    view.from_frame(frame, point).await
}

/// Waits for what a step set off, which may be another page, and adds what the page asked meanwhile.
async fn after(view: &AgentPage, mut done: Value) -> Value {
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
            "The page asked “{words}”, and Misty said no to it. Tell the person if they have to do this step."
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
    agree(view, hand, &args, &found).await?;
    if confirm::page_origin(view) != origin {
        return Err(CHANGED.to_owned());
    }
    // Puts the focus there, if it is the same still.
    args["seal"] = json!(found.seal);
    call_about(view, "write", args).await?;
    hand.may(view, &found.targets)?;
    hand.touches(view, &found.targets)?;
    dialogs::take(view.id());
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
    /// Misty never pays, and asks nobody about it.
    Never,
    Ask(&'static str),
    Nothing,
}

/// Paying is never done. Sending, deleting and publishing are asked about, unless the person settled that
/// for exactly this website in Full access. A control that says nothing of itself is asked about in every
/// other mode, and a kind that Misty doesn't know in all of them.
fn stop(kind: &str, unclear: bool, asks_rest: bool, settled: bool) -> Stop {
    if confirm::is_permanently_blocked(kind) {
        return Stop::Never;
    }
    match confirm::KINDS.into_iter().find(|known| *known == kind) {
        Some(_) if settled => Stop::Nothing,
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
) -> Result<(), String> {
    let policy = policy(view, hand.facts());
    // What is in a frame belongs to another website than the page, so no answer is kept for it.
    let inside = frame_of(view, args).map(|frame| view.frame_host(frame).unwrap_or_default());
    let origin = match inside {
        Some(_) => String::new(),
        None => confirm::page_origin(view),
    };
    let settled = confirm::granted(policy.grant_set.as_ref(), &origin, &found.kind);
    let kind = match stop(&found.kind, found.unclear, policy.ask_rest, settled) {
        Stop::Nothing => return Ok(()),
        Stop::Never => {
            return Err(
                "This could pay or buy something, which Misty never does. Ask the person to do this step."
                    .to_owned(),
            )
        }
        Stop::Ask(kind) => kind,
    };
    let site = view
        .url()
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    let control = match inside {
        Some(host) if !host.is_empty() => format!("{} in a frame from {host}", found.control),
        Some(_) => format!("{} in a frame", found.control),
        None => found.control.clone(),
    };
    let asked = confirm::PageAsk {
        kind,
        control: &control,
        site: &site,
        origin: &origin,
    };
    match confirm::ask_about_page(view.app(), hand.facts(), asked).await {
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
    fn sending_deleting_and_publishing_ask_in_every_mode_and_paying_never_happens() {
        for asks_rest in [true, false] {
            for kind in ["send", "delete", "publish"] {
                assert_eq!(stop(kind, false, asks_rest, false), Stop::Ask(kind));
            }
            for settled in [true, false] {
                assert_eq!(stop("payment", false, asks_rest, settled), Stop::Never);
            }
            assert_eq!(stop("", false, asks_rest, false), Stop::Nothing);
            assert_eq!(
                stop("something new", false, asks_rest, true),
                Stop::Ask(confirm::OTHER_KIND)
            );
        }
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

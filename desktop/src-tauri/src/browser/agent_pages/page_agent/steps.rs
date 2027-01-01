//! The steps on what a page shows that chats and Bots share: every way to point, tick, choose and press, and looking
//! one thing up. What changes a page goes through `act`, so it is judged and asked about the way a click is.

use misty_agents::tools::PageStep;
use serde_json::{json, Value};

use super::act::{self, named, Hand};
use super::{call, call_about};
use crate::browser::agent_pages::page::{input::Click, AgentPage};

/// Whether a step only looks, so it needs nobody's leave to touch the page.
pub(in crate::browser) const fn looks(step: PageStep) -> bool {
    matches!(
        step,
        PageStep::Get | PageStep::Is | PageStep::ScrollTo | PageStep::Highlight
    )
}

/// Does a step that only looks.
pub(in crate::browser) async fn look(
    view: &AgentPage,
    step: PageStep,
    args: &Value,
) -> Result<Value, String> {
    let given = |name: &str| {
        args[name]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    match step {
        PageStep::Get => match args["what"].as_str().unwrap_or("") {
            "url" => Ok(json!({ "value": view.url()?.to_string() })),
            "title" => Ok(json!({ "value": view.title() })),
            what => {
                let asked = json!({
                    "what": what, "name": given("name"), "selector": given("selector"),
                });
                let found = call_about(view, "get", asked).await?;
                Ok(json!({ "value": found["value"], "truncated": found["truncated"] == true }))
            }
        },
        PageStep::Is => {
            let mut asked = named(args)?;
            asked["state"] = args["state"].clone();
            let found = call_about(view, "is", asked).await?;
            Ok(json!({ "element": found["name"], "value": found["value"] }))
        }
        PageStep::ScrollTo => {
            let found = call_about(view, "reveal", named(args)?).await?;
            Ok(json!({ "element": found["name"], "box": found["box"] }))
        }
        PageStep::Highlight => {
            let found = call_about(view, "highlight", named(args)?).await?;
            Ok(json!({ "highlighted": found["name"] }))
        }
        _ => Err(unknown(step)),
    }
}

fn unknown(step: PageStep) -> String {
    format!("Misty's browser can't do “{}” here.", step.names().1)
}

/// Does a step that touches the page.
pub(in crate::browser) async fn touch(
    view: &AgentPage,
    hand: &dyn Hand,
    step: PageStep,
    args: &Value,
) -> Result<Value, String> {
    match step {
        PageStep::DoubleClick => act::click(view, hand, args, Click::Twice).await,
        PageStep::RightClick => act::click(view, hand, args, Click::Right).await,
        PageStep::Hover => act::hover(view, hand, args).await,
        PageStep::Focus => act::place_cursor(view, hand, args, "focus").await,
        PageStep::SelectAll => act::place_cursor(view, hand, args, "selectAll").await,
        PageStep::Check => tick(view, hand, args, true).await,
        PageStep::Uncheck => tick(view, hand, args, false).await,
        PageStep::Select => {
            act::refuse_all_but_lists(view, args).await?;
            act::write(view, hand, &only(args, &["selector", "label", "text"])).await
        }
        PageStep::Clear => {
            let mut empty = named(args)?;
            empty["text"] = json!("");
            act::write(view, hand, &empty).await
        }
        PageStep::Press => act::write(view, hand, &only(args, &["selector", "label", "key"])).await,
        PageStep::InsertText => act::insert(view, hand, args).await,
        PageStep::Drag => act::drag(view, hand, args).await,
        PageStep::Mouse => act::mouse(view, hand, args).await,
        _ => Err(unknown(step)),
    }
}

fn only(args: &Value, names: &[&str]) -> Value {
    names
        .iter()
        .map(|name| ((*name).to_owned(), args[*name].clone()))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Ticks a box or takes its tick out. One that is right already isn't touched.
async fn tick(
    view: &AgentPage,
    hand: &dyn Hand,
    args: &Value,
    wanted: bool,
) -> Result<Value, String> {
    let asked = named(args)?;
    let before = call_about(view, "tick", asked.clone()).await?;
    if before["ticked"] == wanted {
        return Ok(json!({ "element": before["name"], "checked": wanted, "changed": false }));
    }
    if !wanted && before["stays"] == true {
        return Err(
            "A choice like this loses its tick only when another one is ticked.".to_owned(),
        );
    }
    let mut done = act::click(view, hand, args, Click::Once).await?;
    // The click may have led to another page, where the box is gone.
    if let Ok(now) = call_about(view, "tick", asked).await {
        done["checked"] = now["ticked"].clone();
        done["changed"] = json!(now["ticked"] == wanted);
    }
    Ok(done)
}

/// Whether a page is where a wait wants it: loaded or quiet, at an address, with some words or an element on it.
pub(in crate::browser) async fn arrived(view: &AgentPage, args: &Value) -> Result<bool, String> {
    let given = |name: &str| {
        args[name]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let (selector, text, url, state) = (
        given("selector"),
        given("text"),
        given("url"),
        given("state"),
    );
    if let Some(wanted) = url {
        let at = view.url()?.to_string();
        let met = if wanted.contains('*') {
            crate::browser::agent_pages::page::rules::fits(wanted, &at)
        } else {
            at.contains(wanted)
        };
        if !met {
            return Ok(false);
        }
    }
    let loaded = call(view, "waitCheck", json!({})).await.unwrap_or_default();
    if loaded["challenge"] == true {
        return Ok(false);
    }
    if selector.is_some() || text.is_some() {
        let asked = json!({ "selector": selector, "text": text, "gone": state == Some("gone") });
        return Ok(call_about(view, "waitFor", asked).await?["met"] == true);
    }
    match state {
        Some("quiet") => {
            let started = std::time::Instant::now();
            let asked = json!({ "quietMs": 500, "maxMs": 2000 });
            call(view, "settle", asked).await?;
            Ok(loaded["complete"] == true
                && started.elapsed() < std::time::Duration::from_millis(1900))
        }
        Some("loaded") => Ok(loaded["complete"] == true),
        _ => Ok(loaded["ready"] == true),
    }
}

//! Tools a Misty window serves to agents working in its Space.
//!
//! A window offers its tools for one Space. Listing them and calling them both
//! need the run's own account and the window it was started from.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use serde_json::{json, Value};
use tauri::Webview;

use crate::project::person_window;

const MAX_TOOLS: usize = 128;
const MAX_DESCRIPTION: usize = 2_000;
const MAX_SCHEMA_BYTES: usize = 16 * 1024;
const MAX_NAME: usize = 64;

#[derive(Clone)]
struct Offer {
    space: String,
    tools: Vec<Value>,
}

static OFFERS: LazyLock<Mutex<HashMap<String, Offer>>> = LazyLock::new(Default::default);

fn offers() -> MutexGuard<'static, HashMap<String, Offer>> {
    OFFERS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn parse(raw: &Value) -> Result<Value, String> {
    let Some(name) = raw["name"]
        .as_str()
        .filter(|name| !name.is_empty() && name.len() <= MAX_NAME)
    else {
        return Err("A tool needs a name of up to 64 characters.".into());
    };
    let schema = raw
        .get("inputSchema")
        .cloned()
        .unwrap_or_else(|| json!({ "type": "object" }));
    if !schema.is_object() || schema.to_string().len() > MAX_SCHEMA_BYTES {
        return Err(format!("The input of {name} must be a small JSON schema."));
    }
    let description: String = raw["description"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(MAX_DESCRIPTION)
        .collect();
    Ok(json!({
        "name": name,
        "description": description,
        "inputSchema": schema,
        "annotations": { "readOnlyHint": raw["annotations"]["readOnlyHint"] == true },
    }))
}

fn offer(window: &str, space: &str, raw: &[Value]) -> Result<(), String> {
    if raw.len() > MAX_TOOLS {
        return Err("The window offers too many tools.".into());
    }
    let tools = raw.iter().map(parse).collect::<Result<_, _>>()?;
    let space = space.to_owned();
    offers().insert(window.to_owned(), Offer { space, tools });
    Ok(())
}

pub(crate) fn close_window(window: &str) {
    offers().remove(window);
}

pub(crate) fn forget_closed(open: impl Fn(&str) -> bool) {
    offers().retain(|window, _| open(window));
}

#[tauri::command]
pub fn space_tools_offer(
    webview: Webview,
    space_id: String,
    tools: Vec<Value>,
) -> Result<(), String> {
    person_window(&webview)?;
    offer(webview.label(), &space_id, &tools)
}

#[tauri::command]
pub fn space_tools_withdraw(webview: Webview) -> Result<(), String> {
    person_window(&webview)?;
    close_window(webview.label());
    Ok(())
}

/// The tools one run may use, and the window that answers them.
pub(crate) struct RunTools {
    pub(crate) tools: Vec<Value>,
    window: String,
}

impl RunTools {
    /// The window to ask, when it offers this exact action.
    pub(crate) fn route(&self, internal: &str, input: &Value) -> Option<String> {
        let domain = internal.strip_prefix("app.misty.")?;
        let tool = self.tools.iter().find(|tool| tool["name"] == domain)?;
        if domain != "help" {
            let action = super::domain_router::action_of(input);
            if action.is_empty()
                || !tool["inputSchema"]["properties"]["action"]["enum"]
                    .as_array()?
                    .iter()
                    .any(|allowed| allowed == action)
            {
                return None;
            }
        }
        Some(self.window.clone())
    }
}

pub(crate) fn for_run(
    run_id: &str,
    account: &str,
    context: &Value,
    active: impl Fn(&str, &str, &str) -> bool,
) -> Option<RunTools> {
    let space = context["spaceId"].as_str()?;
    if account.trim().is_empty()
        || context["runId"] != run_id
        || context["account"] != account
        || matches!(space.trim(), "" | "personal" | "none")
    {
        return None;
    }
    let wanted = context["toolsWindowLabel"]
        .as_str()
        .filter(|value| !value.is_empty())
        .or_else(|| context["windowLabel"].as_str())?;
    // Don't hold the lock across window checks. An older run with no label can
    // only use a single unambiguous window of the same account.
    let candidates: Vec<_> = offers()
        .iter()
        .filter(|(window, offer)| {
            offer.space == space
                && !offer.tools.is_empty()
                && (wanted.is_empty() || *window == wanted)
        })
        .map(|(window, offer)| (window.clone(), offer.tools.clone()))
        .collect();
    let mut matching = candidates
        .into_iter()
        .filter(|(window, _)| active(window, account, space));
    let (window, tools) = matching.next()?;
    matching
        .next()
        .is_none()
        .then_some(RunTools { tools, window })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_and_calling_share_one_exact_live_owner() {
        let ctx = json!({"runId":"r", "spaceId":"scoped", "account":"a", "windowLabel":"one"});
        let find = |context: &Value| {
            for_run("r", "a", context, |window, account, space| {
                window != "foreign" && account == "a" && space == "scoped"
            })
        };
        for (window, space, action) in [
            ("one", "scoped", "read"),
            ("two", "scoped", "write"),
            ("other", "other", "delete"),
            ("foreign", "scoped", "update"),
        ] {
            let tools =
                [json!({"name":"docs", "inputSchema":{"properties":{"action":{"enum":[action]}}}})];
            offer(window, space, &tools).unwrap();
        }
        let scoped = find(&ctx).unwrap();
        assert_eq!(
            scoped.tools[0]["inputSchema"]["properties"]["action"]["enum"],
            json!(["read"])
        );
        let pick = |action| scoped.route("app.misty.docs", &json!({"action":action}));
        assert_eq!(pick(" read ").unwrap(), "one");
        assert!(pick("write").is_none());
        for (key, value) in [
            ("account", "different"),
            ("runId", "other"),
            ("spaceId", ""),
            ("spaceId", "personal"),
            ("windowLabel", "foreign"),
            ("windowLabel", "other"),
            ("windowLabel", ""),
        ] {
            let mut wrong = ctx.clone();
            wrong[key] = json!(value);
            assert!(find(&wrong).is_none());
        }
        close_window("one");
        assert!(find(&ctx).is_none());
        let mut unlabelled = ctx;
        unlabelled["windowLabel"] = json!("");
        assert_eq!(find(&unlabelled).unwrap().window, "two");
        forget_closed(|_| false);
        assert!(find(&unlabelled).is_none());
    }
}

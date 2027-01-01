//! What a Misty window lets agents do in it: its tabs, toolkit, terminals and the like, always in the window the run
//! belongs to.
//! Everything in a Space comes from the background program, with no window (`agent_host.rs`).
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use serde_json::{json, Value};
use tauri::Webview;

use crate::project::person_window;

const MAX_TOOLS: usize = 128;
const MAX_DESCRIPTION: usize = 2_000;
const MAX_SCHEMA_BYTES: usize = 16 * 1024;
const MAX_NAME: usize = 64;

/// The tools each window offers.
static OFFERS: LazyLock<Mutex<HashMap<String, Vec<Value>>>> = LazyLock::new(Default::default);

fn offers() -> MutexGuard<'static, HashMap<String, Vec<Value>>> {
    OFFERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `help` describes the other window domains.
fn is_a_windows_own(tool: &Value) -> bool {
    let Some(name) = tool["name"].as_str() else {
        return false;
    };
    name == "help"
        || misty_agents::tools::window_action_specs()
            .iter()
            .any(|spec| spec.domain == name)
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

/// Keeps what a window offers. Any other domain is ignored.
fn offer(window: &str, raw: &[Value]) -> Result<(), String> {
    if raw.len() > MAX_TOOLS {
        return Err("The window offers too many tools.".into());
    }
    let tools = raw
        .iter()
        .filter(|tool| is_a_windows_own(tool))
        .map(parse)
        .collect::<Result<_, _>>()?;
    offers().insert(window.to_owned(), tools);
    Ok(())
}

pub(crate) fn close_window(window: &str) {
    offers().remove(window);
}

pub(crate) fn forget_closed(open: impl Fn(&str) -> bool) {
    offers().retain(|window, _| open(window));
}

#[tauri::command]
pub fn space_tools_offer(webview: Webview, tools: Vec<Value>) -> Result<(), String> {
    person_window(&webview)?;
    offer(webview.label(), &tools)
}

#[tauri::command]
pub fn space_tools_withdraw(webview: Webview) -> Result<(), String> {
    person_window(&webview)?;
    close_window(webview.label());
    Ok(())
}

/// What one run may do in its own window.
pub(crate) struct RunTools {
    pub(crate) tools: Vec<Value>,
    window: String,
}

fn offers_action(tools: &[Value], domain: &str, input: &Value) -> bool {
    let Some(tool) = tools.iter().find(|tool| tool["name"] == domain) else {
        return false;
    };
    if domain == "help" {
        return true;
    }
    let action = crate::agents::run_control::tool_policy::action_of(input);
    !action.is_empty()
        && tool["inputSchema"]["properties"]["action"]["enum"]
            .as_array()
            .is_some_and(|allowed| allowed.iter().any(|entry| entry == action))
}

impl RunTools {
    /// The window that serves this exact tool and action.
    pub(crate) fn route(&self, internal: &str, input: &Value) -> Option<String> {
        let domain = internal.strip_prefix("app.misty.")?;
        offers_action(&self.tools, domain, input).then(|| self.window.clone())
    }
}

/// What the run's own window offers. A run that names none, such as one a schedule started, gets the only one open.
pub(crate) fn for_run(
    run_id: &str,
    account: &str,
    context: &Value,
    active: impl Fn(&str, &str) -> bool,
) -> Option<RunTools> {
    if account.trim().is_empty() || context["runId"] != run_id || context["account"] != account {
        return None;
    }
    let wanted = ["toolsWindowLabel", "windowLabel"]
        .iter()
        .filter_map(|key| context[*key].as_str().map(str::trim))
        .find(|label| !label.is_empty());
    let mut open: Vec<(String, Vec<Value>)> = offers()
        .iter()
        .filter(|(window, tools)| {
            !tools.is_empty() && wanted.is_none_or(|wanted| wanted == window.as_str())
        })
        .map(|(window, tools)| (window.clone(), tools.clone()))
        .collect();
    open.retain(|(window, _)| active(window, account));
    if open.len() != 1 {
        return None;
    }
    let (window, tools) = open.pop()?;
    Some(RunTools { tools, window })
}

/// Fallback window routing for host-started runs (no explicit `toolsWindowLabel`) or signed-out
/// local sessions when multiple Misty windows of the same owner are open. Prefers the focused
/// window, then the sole matching window.
pub(crate) fn for_fallback_window(
    preferred: Option<&str>,
    active: impl Fn(&str) -> bool,
) -> Option<RunTools> {
    let mut open: Vec<(String, Vec<Value>)> = offers()
        .iter()
        .filter(|(window, tools)| !tools.is_empty() && active(window))
        .map(|(window, tools)| (window.clone(), tools.clone()))
        .collect();
    if open.is_empty() {
        return None;
    }
    if let Some(wanted) = preferred.filter(|label| !label.is_empty()) {
        if let Some(pos) = open.iter().position(|(window, _)| window == wanted) {
            let (window, tools) = open.swap_remove(pos);
            return Some(RunTools { tools, window });
        }
    }
    if open.len() == 1 {
        let (window, tools) = open.pop()?;
        return Some(RunTools { tools, window });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, actions: &[&str]) -> Value {
        json!({ "name": name, "inputSchema": { "properties": { "action": { "enum": actions } } } })
    }

    #[test]
    fn a_run_reaches_only_its_own_window_and_only_what_a_window_serves() {
        forget_closed(|_| false);
        offer(
            "win-a",
            &[
                tool("app", &["navigate"]),
                tool("terminals", &["read"]),
                tool("spaces", &["info"]),
                tool("docs", &["read"]),
                json!({ "name": "memory", "inputSchema": 1 }),
            ],
        )
        .unwrap();
        offer("win-b", &[tool("app", &["ui_state"])]).unwrap();
        let active = |_: &str, account: &str| account == "acct-1";
        let context =
            |window: &str| json!({ "runId": "r", "account": "acct-1", "toolsWindowLabel": window });

        let own = for_run("r", "acct-1", &context("win-a"), active).unwrap();
        // A Space's tools come from the background program, whatever a window says.
        assert_eq!(own.tools.len(), 2);
        for (name, action) in [
            ("app.misty.app", "navigate"),
            ("app.misty.terminals", "read"),
        ] {
            assert_eq!(
                own.route(name, &json!({ "action": action })).as_deref(),
                Some("win-a")
            );
        }
        for (name, action) in [
            ("app.misty.app", "ui_state"),
            ("app.misty.spaces", "info"),
            ("app.misty.docs", "read"),
        ] {
            assert!(own.route(name, &json!({ "action": action })).is_none());
        }

        assert!(for_run("r", "other", &context("win-a"), active).is_none());
        assert!(for_run("other", "acct-1", &context("win-a"), active).is_none());
        assert!(for_run("r", "acct-1", &context(""), active).is_none());
        close_window("win-a");
        assert!(for_run("r", "acct-1", &context("win-a"), active).is_none());
        assert!(for_run("r", "acct-1", &context(""), active).is_some());
        forget_closed(|_| false);
    }
}

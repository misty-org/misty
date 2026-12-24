//! Tools Misty windows serve to agents working for the owner's account.
//!
//! Splits window-only tools (`app`, `theme`, `preview`, `editor`) — which always bind
//! strictly to the run's own `toolsWindowLabel` / `windowLabel` — from account/Space
//! tools (`spaces`, `library`, `projects`, `memory`, `docs`, `sheets`, `slides`,
//! `canvas`, `whiteboard`, `calendar`, `pages`, `bots`, `automations`, `help`), which
//! route by explicit `spaceId` across any active window of the same account.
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

/// Domains that operate on a specific desktop window's UI state rather than
/// account-wide or Space-scoped data.
pub(crate) fn is_window_only_domain(domain: &str) -> bool {
    matches!(domain, "app" | "theme" | "preview" | "editor")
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
    let space = space.trim().to_owned();
    offers().insert(window.to_owned(), Offer { space, tools });
    super::mcp::notify_tools_list_changed();
    Ok(())
}

pub(crate) fn close_window(window: &str) {
    let removed = offers().remove(window).is_some();
    if removed {
        super::mcp::notify_tools_list_changed();
    }
}

pub(crate) fn forget_closed(open: impl Fn(&str) -> bool) {
    let mut map = offers();
    let before = map.len();
    map.retain(|window, _| open(window));
    let changed = map.len() != before;
    drop(map);
    if changed {
        super::mcp::notify_tools_list_changed();
    }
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

#[derive(Clone)]
struct WindowOffer {
    window: String,
    space: String,
    tools: Vec<Value>,
}

/// The tools one run may use, split between window-only tools (bound to `window`)
/// and account/Space tools (routable by `spaceId` across active windows of the same account).
pub(crate) struct RunTools {
    pub(crate) tools: Vec<Value>,
    window: String,
    default_space: String,
    peers: Vec<WindowOffer>,
}

fn offers_action(tools: &[Value], domain: &str, input: &Value) -> bool {
    let Some(tool) = tools.iter().find(|tool| tool["name"] == domain) else {
        return false;
    };
    if domain == "help" {
        return true;
    }
    let action = super::domain_router::action_of(input);
    !action.is_empty()
        && tool["inputSchema"]["properties"]["action"]["enum"]
            .as_array()
            .is_some_and(|allowed| allowed.iter().any(|entry| entry == action))
}

impl RunTools {
    /// Returns the window label that serves this exact tool and action.
    ///
    /// Window-only domains (`app`, `theme`, `preview`, `editor`) always route to the
    /// run's own window. Account/Space domains prefer a window serving the requested
    /// `spaceId` (from `input["spaceId"]` or the run's default Space), falling back to
    /// the run's window or an active peer window of the same account that offers it.
    pub(crate) fn route(&self, internal: &str, input: &Value) -> Option<String> {
        let domain = internal.strip_prefix("app.misty.")?;
        if is_window_only_domain(domain) {
            let own = self.peers.iter().find(|p| p.window == self.window)?;
            return offers_action(&own.tools, domain, input).then(|| self.window.clone());
        }

        let target_space = input["spaceId"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.default_space.as_str());

        if !target_space.is_empty() {
            if let Some(exact) = self
                .peers
                .iter()
                .find(|p| p.space == target_space && offers_action(&p.tools, domain, input))
            {
                return Some(exact.window.clone());
            }
        }
        if let Some(own) = self
            .peers
            .iter()
            .find(|p| p.window == self.window && offers_action(&p.tools, domain, input))
        {
            return Some(own.window.clone());
        }
        self.peers
            .iter()
            .find(|p| offers_action(&p.tools, domain, input))
            .map(|p| p.window.clone())
    }
}

fn merge_tools(primary_window: &str, peers: &[WindowOffer]) -> Vec<Value> {
    let mut merged: Vec<Value> = Vec::new();
    let mut push_tool = |tool: &Value| {
        let Some(name) = tool["name"].as_str() else {
            return;
        };
        if let Some(existing) = merged.iter_mut().find(|t| t["name"] == name) {
            if let (Some(dst), Some(src)) = (
                existing["inputSchema"]["properties"]["action"]["enum"].as_array_mut(),
                tool["inputSchema"]["properties"]["action"]["enum"].as_array(),
            ) {
                for action in src {
                    if !dst.contains(action) {
                        dst.push(action.clone());
                    }
                }
            }
        } else {
            merged.push(tool.clone());
        }
    };

    // Primary window contributes both window-only and Space/account tools.
    if let Some(own) = peers.iter().find(|p| p.window == primary_window) {
        for tool in &own.tools {
            push_tool(tool);
        }
    }
    // Other active windows of the same account contribute account/Space tools (never window-only).
    for peer in peers.iter().filter(|p| p.window != primary_window) {
        for tool in &peer.tools {
            let name = tool["name"].as_str().unwrap_or("");
            if !is_window_only_domain(name) {
                push_tool(tool);
            }
        }
    }
    merged
}

pub(crate) fn for_run(
    run_id: &str,
    account: &str,
    context: &Value,
    active: impl Fn(&str, &str) -> bool,
) -> Option<RunTools> {
    if account.trim().is_empty() || context["runId"] != run_id || context["account"] != account {
        return None;
    }
    let default_space = context["spaceId"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "none")
        .unwrap_or("")
        .to_owned();
    let wanted = context["toolsWindowLabel"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| context["windowLabel"].as_str().map(str::trim))
        .unwrap_or("");

    let all: Vec<WindowOffer> = offers()
        .iter()
        .filter(|(_, offer)| !offer.tools.is_empty())
        .map(|(window, offer)| WindowOffer {
            window: window.clone(),
            space: offer.space.clone(),
            tools: offer.tools.clone(),
        })
        .collect();

    let peers: Vec<WindowOffer> = all
        .into_iter()
        .filter(|entry| active(&entry.window, account))
        .collect();
    if peers.is_empty() {
        return None;
    }

    let primary_window = if !wanted.is_empty() {
        peers
            .iter()
            .find(|p| p.window == wanted)
            .map(|p| p.window.clone())?
    } else if !default_space.is_empty() {
        let mut space_matches = peers.iter().filter(|p| p.space == default_space);
        let first = space_matches.next()?;
        if space_matches.next().is_some() {
            return None;
        }
        first.window.clone()
    } else if peers.len() == 1 {
        peers[0].window.clone()
    } else {
        return None;
    };

    let tools = merge_tools(&primary_window, &peers);
    if tools.is_empty() {
        return None;
    }
    Some(RunTools {
        tools,
        window: primary_window,
        default_space,
        peers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_window_only_tools_from_account_space_tools_and_allows_personal_runs() {
        forget_closed(|_| false);
        for (window, space, tools) in [
            (
                "win-a",
                "space-1",
                vec![
                    json!({"name":"app", "inputSchema":{"properties":{"action":{"enum":["navigate"]}}}}),
                    json!({"name":"spaces", "inputSchema":{"properties":{"action":{"enum":["info"]}}}}),
                    json!({"name":"docs", "inputSchema":{"properties":{"action":{"enum":["read"]}}}}),
                ],
            ),
            (
                "win-b",
                "space-2",
                vec![
                    json!({"name":"app", "inputSchema":{"properties":{"action":{"enum":["ui_state"]}}}}),
                    json!({"name":"spaces", "inputSchema":{"properties":{"action":{"enum":["info","messages_read"]}}}}),
                    json!({"name":"docs", "inputSchema":{"properties":{"action":{"enum":["edit"]}}}}),
                ],
            ),
            (
                "win-foreign",
                "space-1",
                vec![
                    json!({"name":"docs", "inputSchema":{"properties":{"action":{"enum":["delete"]}}}}),
                ],
            ),
        ] {
            offer(window, space, &tools).unwrap();
        }

        let active = |window: &str, account: &str| window != "win-foreign" && account == "acct-1";

        // Personal / multi-Space run (spaceId empty or "personal") is NOT rejected.
        let personal_ctx = json!({
            "runId": "r-personal",
            "spaceId": "personal",
            "account": "acct-1",
            "toolsWindowLabel": "win-a"
        });
        let personal = for_run("r-personal", "acct-1", &personal_ctx, active).unwrap();

        // Window-only tool routes strictly to win-a and never borrows win-b's app.ui_state.
        assert_eq!(
            personal
                .route("app.misty.app", &json!({"action": "navigate"}))
                .as_deref(),
            Some("win-a")
        );
        assert!(personal
            .route("app.misty.app", &json!({"action": "ui_state"}))
            .is_none());

        // Account/Space tools route by explicit spaceId across active windows of the same account!
        assert_eq!(
            personal
                .route(
                    "app.misty.spaces",
                    &json!({"action": "messages_read", "spaceId": "space-2"})
                )
                .as_deref(),
            Some("win-b")
        );
        assert_eq!(
            personal
                .route(
                    "app.misty.docs",
                    &json!({"action": "read", "spaceId": "space-1"})
                )
                .as_deref(),
            Some("win-a")
        );

        // Wrong account or foreign window is still rejected.
        let foreign_ctx = json!({
            "runId": "r-personal",
            "spaceId": "space-1",
            "account": "acct-1",
            "toolsWindowLabel": "win-foreign"
        });
        assert!(for_run("r-personal", "acct-1", &foreign_ctx, active).is_none());
        assert!(for_run("r-personal", "other-acct", &personal_ctx, active).is_none());

        close_window("win-a");
        assert!(for_run("r-personal", "acct-1", &personal_ctx, active).is_none());
        forget_closed(|_| false);
    }
}

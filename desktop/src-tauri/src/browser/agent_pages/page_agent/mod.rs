use crate::browser::agent_pages::page::AgentPage;
use crate::browser::{
    browser_target_observation, resolve_agent_page, BrowserAgentExecuteRequest, BrowserSessionState,
};
use serde_json::{json, Value};
use std::time::Duration;
use tauri::AppHandle;

mod batch;
mod consent;
pub(crate) use consent::answer_consent_after_load;
use consent::decline_consent;
mod execute;
mod judge;
pub(crate) use judge::{judge_point, page_controls, scope_site};
mod frames;
pub(in crate::browser) use execute::execute;
mod navigation;
pub(in crate::browser) use navigation::{first_load, navigate, picture};
mod host;
pub(in crate::browser) use batch::upload;
use host::TabHost;
pub(crate) use host::CURSOR_GLIDE_MS;

/// Checks whether an agent may act on `url`, delegating sensitive banking/crypto/payment/adult
/// domain lists and SSRF protection directly to `misty_cef::network_guard::NetworkGuard`.
pub(in crate::browser) fn site_blocked(url: &url::Url) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let decision = if let Some(cef) = misty_cef::CefBrowserManager::global() {
        cef.network_guard.check_url(url.as_str(), true)
    } else {
        misty_cef::network_guard::NetworkGuard::default().check_url(url.as_str(), true)
    };
    match decision {
        misty_cef::network_guard::BlockDecision::Allow => None,
        misty_cef::network_guard::BlockDecision::Block { reason, .. } => Some(format!(
            "browser_site_blocked: {reason} Ask the person to do this step."
        )),
    }
}

const RUNTIME: &str = misty_page_runtime::RUNTIME;
const SNAPSHOT_CHARS: u64 = 24_000;

pub(in crate::browser) fn handles(operation: &str) -> bool {
    matches!(
        operation,
        "browser.snapshot"
            | "browser.find"
            | "browser.extract"
            | "browser.wait_for"
            | "browser.console"
            | "browser.network"
            | "browser.storage"
            | "browser.verify"
            | "browser.highlight"
            | "browser.emulate"
            | "browser.pdf"
            | "browser.page_tools"
            | "browser.signins"
            | "browser.steps"
            | "browser.fill_form"
            | "browser.skill"
    )
}

pub(in crate::browser) fn acts(operation: &str) -> bool {
    matches!(
        operation,
        "browser.steps" | "browser.fill_form" | "browser.skill"
    )
}

pub(in crate::browser) async fn call(
    page: &AgentPage,
    operation: &str,
    args: Value,
    semantic: bool,
) -> Result<Value, String> {
    call_at(page, None, operation, args, semantic).await
}

fn frame_of(view: &AgentPage, reference: Option<&str>) -> Option<(u64, String)> {
    reference.and_then(|reference| frames::frame_of(view.id(), reference))
}

async fn call_at(
    page: &AgentPage,
    frame: Option<u64>,
    operation: &str,
    args: Value,
    semantic: bool,
) -> Result<Value, String> {
    let semantic = if semantic {
        format!(
            "args.readSemantic = ({});",
            misty_page_runtime::browser::SEMANTIC_SNAPSHOT
        )
    } else {
        String::new()
    };
    let invocation = format!(
        "const args = {}; {semantic}",
        serde_json::to_string(&args).map_err(|error| error.to_string())?
    );
    let light = misty_page_runtime::light_body(operation, &invocation);
    let mut raw = page.beside(frame, light).await?;
    if misty_page_runtime::missing(&raw) {
        raw = page
            .beside(frame, misty_page_runtime::full_body(operation, &invocation))
            .await?;
    }
    serde_json::from_str(&raw).map_err(|error| format!("The page returned invalid data: {error}"))
}

async fn with_frame_trees(view: &AgentPage, snapshot: &mut Value) {
    let reads = frames::trees(view).await;
    if let (false, Some(tree)) = (reads.is_empty(), snapshot["tree"].as_str()) {
        snapshot["tree"] = json!(frames::splice_trees(tree, &reads));
        snapshot["skills"] = frames::merge_skills(&snapshot["skills"], &reads);
    }
}

fn page_error(result: &Value, fallback: &str) -> String {
    let message = result["error"].as_str().unwrap_or(fallback);
    match result["errorCode"].as_str() {
        Some("browser_snapshot_stale") => format!("browser_snapshot_stale: {message}"),
        _ => message.to_owned(),
    }
}

fn rejected(code: &str, message: impl Into<String>) -> Value {
    json!({"status": "failure", "attempted": false, "tool_error": {"code": code, "message": message.into()}})
}

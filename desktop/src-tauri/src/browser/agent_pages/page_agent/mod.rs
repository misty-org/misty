//! Reading and using an agent's page through Misty's own script beside it (`page-script/`), which the
//! page's scripts can neither see nor change.

use crate::browser::agent_pages::page::AgentPage;
use crate::browser::BrowserSessionState;
use serde_json::{json, Value};
use std::time::Duration;

pub(in crate::browser) mod act;
mod consent;
pub(crate) use consent::answer_consent_after_load;
mod frames;
mod judge;
pub(crate) use judge::scope_site;
pub(in crate::browser) mod steps;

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

/// Built from `page-script/` by `npm run build:page`.
const SCRIPT: &str = include_str!("page_script.js");
const MISSING: &str = "missing";

/// Asks the script one thing. What it answers with "no" comes back as an error, in words for the agent.
pub(in crate::browser) async fn call(
    page: &AgentPage,
    operation: &str,
    args: Value,
) -> Result<Value, String> {
    call_at(page, None, operation, args).await
}

/// The same in a frame of another site, one from `AgentPage::frames`.
async fn call_at(
    page: &AgentPage,
    frame: Option<u64>,
    operation: &str,
    args: Value,
) -> Result<Value, String> {
    let ask = format!(
        "const page = globalThis.__mistyAgentPageV1;\nif (typeof page?.call !== 'function') return '{MISSING}';\nreturn JSON.stringify(await page.call('{operation}', {args}));"
    );
    // The script is large, and stays in a document once it was sent there.
    let mut answer = page.beside(frame, ask.clone()).await?;
    if answer == MISSING {
        answer = page.beside(frame, format!("{SCRIPT}\n{ask}")).await?;
    }
    let answer: Value =
        serde_json::from_str(&answer).map_err(|_| "The page gave no usable answer.".to_owned())?;
    if answer["ok"] == true {
        return Ok(answer);
    }
    Err(answer["error"]
        .as_str()
        .unwrap_or("The page couldn't do that.")
        .to_owned())
}

/// Every control and text on the page, with the frames of other sites where they stand in it.
pub(in crate::browser) async fn snapshot(
    view: &AgentPage,
    most_chars: usize,
) -> Result<Value, String> {
    let args = json!({ "candidateId": uuid::Uuid::new_v4().to_string(), "maxChars": most_chars, "maxRefs": 800 });
    let (page, frames) = tokio::join!(call(view, "snapshot", args), frames::trees(view));
    let mut page = page?;
    if let (false, Some(tree)) = (frames.is_empty(), page["tree"].as_str()) {
        page["tree"] = json!(frames::splice_trees(tree, &frames));
    }
    Ok(page)
}

/// Asks about what a step names, in the page or in the frame that its ref came from.
pub(in crate::browser) async fn call_about(
    view: &AgentPage,
    operation: &str,
    mut args: Value,
) -> Result<Value, String> {
    let frame = args["selector"]
        .as_str()
        .and_then(|selector| frames::frame_of(view.id(), selector));
    if let Some((_, document)) = &frame {
        args["documentId"] = json!(document);
    }
    call_at(view, frame.map(|(frame, _)| frame), operation, args).await
}

/// Whether a ref is of something in another website's frame, which has points of its own.
pub(in crate::browser) fn in_frame(view: &AgentPage, selector: &str) -> bool {
    frames::frame_of(view.id(), selector).is_some()
}

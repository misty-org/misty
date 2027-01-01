//! The tools the background program asks the app for: what the window does, and what only the app can do.

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::oneshot;

use super::{
    pending, space_tools_of_run, still_waiting, take_unreceived, Answer, AppToolHost, Asked,
    LocalToolCall, LocalToolOutcome, PendingCall, Waiting, APP_CLOSED, APP_SLOW, APP_UNHEARD,
    CALL_LIMIT, RECEIPT_LIMIT,
};
use std::sync::PoisonError;

const WINDOW_CLOSED_MESSAGE: &str = "Misty isn't open on this computer. Nothing was done.";

/// Bridges a `HostMcpServer` window tool request (`app.*`, `theme.*`, `preview.*`) into the open
/// Misty window serving that run via `misty://agent-app-tool-call`.
pub(crate) async fn call_window_tool(
    app: &AppHandle,
    account: &str,
    run_id: &str,
    domain: &str,
    action: &str,
    arguments: Value,
) -> Result<String, String> {
    let mut input_obj = arguments.as_object().cloned().unwrap_or_default();
    input_obj.insert("action".to_owned(), json!(action));
    let input = Value::Object(input_obj);
    let internal = format!("app.misty.{domain}");

    let window_matches_account = |label: &str| {
        if app.get_webview(label).is_none() {
            return false;
        }
        let win_acct = crate::agents::run_control::windows::account_of_window(label);
        if account.trim().is_empty() {
            win_acct.as_deref().is_none_or(|a| a.trim().is_empty())
        } else {
            win_acct.as_deref() == Some(account)
        }
    };
    let focused_label = app.webview_windows().into_iter().find_map(|(label, win)| {
        (win.is_focused().unwrap_or(false) && window_matches_account(&label)).then_some(label)
    });
    let routed = match space_tools_of_run(app, run_id).await {
        Some(tools) => tools.route(&internal, &input),
        None => {
            let synthesized = json!({ "runId": run_id, "account": account });
            crate::engines::space_tools::for_run(run_id, account, &synthesized, |label, acct| {
                app.get_webview(label).is_some()
                    && crate::agents::run_control::windows::account_of_window(label).as_deref()
                        == Some(acct)
            })
            .or_else(|| {
                crate::engines::space_tools::for_fallback_window(
                    focused_label.as_deref(),
                    window_matches_account,
                )
            })
            .and_then(|tools| tools.route(&internal, &input))
        }
    };
    let Some(label) = routed else {
        return Err(WINDOW_CLOSED_MESSAGE.to_owned());
    };

    let id = uuid::Uuid::new_v4().to_string();
    let call_id = format!("win_{}", uuid::Uuid::new_v4().simple());
    let (send, mut receive) = oneshot::channel();
    let asked = Asked {
        id: &id,
        run_id,
        call_id: &call_id,
        name: &internal,
        input: &input,
        nested_parent: None,
    };
    pending()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(
            id.clone(),
            PendingCall {
                send,
                replay: None,
                label: label.clone(),
                routed: true,
                received: false,
            },
        );
    let mut waiting = Waiting {
        id: id.clone(),
        app,
        answered: false,
    };
    if app.get_webview(&label).is_none()
        || (still_waiting(&id)
            && app
                .emit_to(label.as_str(), "misty://agent-app-tool-call", asked)
                .is_err())
    {
        crate::engines::space_tools::close_window(&label);
        return Err(WINDOW_CLOSED_MESSAGE.to_owned());
    }

    let limit = tokio::time::sleep(CALL_LIMIT);
    tokio::pin!(limit);
    let receipt = tokio::time::sleep(RECEIPT_LIMIT);
    tokio::pin!(receipt);
    let mut awaiting_receipt = true;
    let answer = loop {
        tokio::select! {
            biased;
            res = &mut receive => {
                waiting.answered = true;
                break match res {
                    Ok(ans) => ans,
                    Err(_) => Answer::Uncertain { message: APP_CLOSED.to_owned() },
                };
            }
            () = &mut receipt, if awaiting_receipt => {
                awaiting_receipt = false;
                if take_unreceived(
                    &mut pending().lock().unwrap_or_else(PoisonError::into_inner),
                    &id,
                ) {
                    break Answer::Failed {
                        code: "app_unavailable".to_owned(),
                        message: APP_UNHEARD.to_owned(),
                    };
                }
            }
            () = &mut limit => {
                break Answer::Uncertain { message: APP_SLOW.to_owned() };
            }
        }
    };

    match answer {
        Answer::Done { result } => reply_of(
            &result,
            &json!({ "ok": true, "action": format!("{domain}.{action}") }),
        ),
        Answer::Failed { message, .. } | Answer::Uncertain { message } => Err(message),
    }
}

/// Runs a tool only the app has (`agent.orchestration`, `files.{reveal,tag,history,restore}` and Buddy's `computer.*`),
/// or a files tool on a place outside its chat's folders. The background program has already let it through. `approved`
/// when the owner said yes to exactly this call, so Buddy doesn't ask before the press either. It never opens a folder: `misty_core::files::agent_ask` asks about those itself.
pub(crate) async fn call_desktop_tool(
    app: &AppHandle,
    run_id: &str,
    tool: &str,
    arguments: Value,
    approved: bool,
) -> Result<String, String> {
    let nothing = json!({ "ok": true, "tool": tool });
    #[cfg(any(target_os = "macos", windows))]
    if crate::buddy::tools::is_tool(tool) {
        let result = crate::buddy::tools::call(app, run_id, tool, arguments, approved).await;
        return reply_of(&result, &nothing);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = approved;
    let call = LocalToolCall {
        run_id: run_id.to_owned(),
        call_id: format!("desk_{}", uuid::Uuid::new_v4().simple()),
        turn: 0,
        name: tool.to_owned(),
        input: arguments,
    };
    match (AppToolHost { app: app.clone() }).call(call).await {
        LocalToolOutcome::Result(result) => reply_of(&result, &nothing),
        LocalToolOutcome::Rejected { code, .. }
            if code == "device_unavailable" || code == "app_unavailable" =>
        {
            Err(WINDOW_CLOSED_MESSAGE.to_owned())
        }
        LocalToolOutcome::Rejected { message, .. } => Err(message),
    }
}

/// What a tool answered, as the background program reads it: its data, or its text with the picture beside it.
fn reply_of(result: &Value, nothing: &Value) -> Result<String, String> {
    let blocks = result["content"].as_array().map_or(&[][..], Vec::as_slice);
    let texts: Vec<&str> = blocks
        .iter()
        .filter_map(|block| block["text"].as_str())
        .filter(|text| !text.trim().is_empty())
        .collect();
    if result["isError"] == true {
        return Err(texts.first().copied().unwrap_or("That failed.").to_owned());
    }
    if let Some(picture) = blocks.iter().find(|block| block["type"] == "image") {
        return Ok(json!({
            "text": texts.join("\n"),
            "image": { "data": picture["data"], "mime": picture["mimeType"] },
        })
        .to_string());
    }
    let whole = match texts.first() {
        Some(text) => {
            serde_json::from_str::<Value>(text).unwrap_or_else(|_| json!({ "text": text }))
        }
        None if result.is_null() || result.as_object().is_some_and(serde_json::Map::is_empty) => {
            nothing.clone()
        }
        None => result.clone(),
    };
    Ok(whole.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(result: &Value) -> Result<Value, String> {
        reply_of(result, &json!({ "ok": true })).map(|text| serde_json::from_str(&text).unwrap())
    }

    #[test]
    fn an_answer_goes_back_as_its_data_its_text_or_its_picture() {
        assert_eq!(read(&Value::Null), Ok(json!({ "ok": true })));
        assert_eq!(read(&json!({})), Ok(json!({ "ok": true })));
        assert_eq!(read(&json!({ "tagged": 2 })), Ok(json!({ "tagged": 2 })));
        let said = |text: &str| json!({ "content": [{ "type": "text", "text": text }] });
        assert_eq!(read(&said(r#"{"runs":[]}"#)), Ok(json!({ "runs": [] })));
        assert_eq!(read(&said("Moved.")), Ok(json!({ "text": "Moved." })));
        assert_eq!(
            read(&json!({ "content": [
                { "type": "text", "text": "Clicked." },
                { "type": "image", "data": "AAAA", "mimeType": "image/jpeg" },
                { "type": "text", "text": "The screen after the action." },
            ] })),
            Ok(json!({
                "text": "Clicked.\nThe screen after the action.",
                "image": { "data": "AAAA", "mime": "image/jpeg" },
            }))
        );
    }

    #[test]
    fn a_failed_tool_says_why() {
        let failed = json!({ "isError": true, "content": [{ "type": "text", "text": "No." }] });
        assert_eq!(read(&failed), Err("No.".to_owned()));
        assert_eq!(
            read(&json!({ "isError": true })),
            Err("That failed.".to_owned())
        );
    }
}

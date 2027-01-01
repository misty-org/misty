//! Clicking on a chat's page over in-process CDP with Misty's visible gliding cursor.
//!
//! Resolves the target element directly in the page (by `eN` ref if present, CSS selector,
//! or visible text/label), glides the cursor overlay to its center, plays the click ripple,
//! and dispatches real Chromium mouse events via `Input.dispatchMouseEvent`.

use std::time::Instant;

use serde_json::{json, Value};
use tauri::AppHandle;

use super::{about, check, open::sign_in_at, pages, ready, Step};
use crate::agents::run_control::tool_gate;
use crate::browser::agent_pages::cursor;
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::bot_pages::{act, sign_in};

/// Finds the element by `selector` (snapshot ref, CSS selector, or aria/text label),
/// scrolls it into view, and returns its viewport center coordinates and readable name.
fn resolve_script(selector: &str, label: &str) -> String {
    let args = json!({ "selector": selector, "label": label });
    format!(
        r#"(() => {{
  const args = {args};
  const visible = (el) => {{
    if (!el || !(el instanceof Element)) return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  }};
  let el = null;
  const sel = String(args.selector || '').trim();
  const refMatch = /^(?:ref=)?(e\d{{1,7}})$/.exec(sel);
  if (refMatch) {{
    const refEl = globalThis.__mistyAgentPageV1?.state?.refs?.get(refMatch[1])?.el;
    if (refEl?.isConnected) el = refEl;
  }}
  if (!el && sel) {{
    try {{ el = document.querySelector(sel); }} catch {{ /* not a CSS selector */ }}
  }}
  const needle = String(args.label || (!el ? sel : '')).trim().toLowerCase();
  if (!el && needle) {{
    const candidates = [...document.querySelectorAll('button,a,[role=button],[role=link],[role=menuitem],[role=tab],input[type=submit],input[type=button],label')];
    el = candidates.find((c) => visible(c) && (
      (c.getAttribute('aria-label') || '').toLowerCase().includes(needle) ||
      (c.innerText || c.textContent || c.getAttribute('value') || '').trim().toLowerCase().includes(needle)
    )) || null;
  }}
  if (!el) return {{ ok: false, error: 'Nothing on the page matches that selector or label.' }};
  if (el.closest('[disabled],[aria-disabled=true],[inert]')) return {{ ok: false, error: 'That control is disabled.' }};
  el.scrollIntoView({{ block: 'center', inline: 'center', behavior: 'instant' }});
  const rect = el.getBoundingClientRect();
  if (!(rect.width > 0 && rect.height > 0)) return {{ ok: false, error: 'That element is not visible.' }};
  const name = (el.getAttribute('aria-label') || el.innerText || el.textContent || el.getAttribute('title') || sel).replace(/\s+/g, ' ').trim().slice(0, 120);
  return {{
    ok: true,
    x: rect.left + rect.width / 2,
    y: rect.top + rect.height / 2,
    name,
  }};
}})()"#
    )
}

pub(super) async fn click(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let selector = step.text("selector");
    let label = step.text("label");
    if selector.is_empty() && label.is_empty() {
        return Err(
            "Say what to click with selector (CSS selector or snapshot ref) or label.".to_owned(),
        );
    }
    let facts = tool_gate::facts_of_run(app, &step.run_id).await;
    if facts.planning {
        return Err("This chat only plans now, so nothing is clicked.".to_owned());
    }
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };

    let target = view.evaluate(resolve_script(selector, label)).await?;
    if target["ok"] != true {
        return Err(target["error"]
            .as_str()
            .unwrap_or("Nothing on the page matches that selector.")
            .to_owned());
    }
    let (Some(x), Some(y)) = (target["x"].as_f64(), target["y"].as_f64()) else {
        return Err("Could not compute click coordinates for that element.".to_owned());
    };
    let name = target["name"].clone();

    if let Some(page) = pages().get_mut(&tab) {
        page.clicked = Some(Instant::now());
    }

    // 1. Glide the visible cursor overlay to the target center (respecting pacing mode).
    let wait = cursor::glide_wait();
    view.run(cursor::move_script(x, y, true));
    let _ = view
        .cdp(
            "Input.dispatchMouseEvent",
            json!({ "type": "mouseMoved", "x": x, "y": y }),
        )
        .await;
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }

    // 2. Play the click ripple and dispatch real Chromium mouse down/up events.
    view.run(cursor::click_script(x, y));
    view.cdp(
        "Input.dispatchMouseEvent",
        json!({
            "type": "mousePressed",
            "x": x,
            "y": y,
            "button": "left",
            "buttons": 1,
            "clickCount": 1,
        }),
    )
    .await?;
    view.cdp(
        "Input.dispatchMouseEvent",
        json!({
            "type": "mouseReleased",
            "x": x,
            "y": y,
            "button": "left",
            "buttons": 0,
            "clickCount": 1,
        }),
    )
    .await?;

    let asked = answer_dialog(&view).await;
    act::settled(&view).await;
    match check(step, &tab, &view).await {
        Ok(None) => {}
        Ok(Some(answer)) => return Ok(answer),
        Err(why) if why == sign_in::STILL_LOADING => {
            return Ok(json!({
                "tabId": tab,
                "url": sign_in_at(&tab, &view)?["url"],
                "title": "",
                "clicked": name,
                "loading": true,
                "message": why,
            }));
        }
        Err(why) => return Err(why),
    }
    let mut answer = about(&tab, &view);
    answer["clicked"] = name;
    if let Some(message) = asked {
        answer["message"] = json!(message);
    }
    Ok(answer)
}

/// Answers a dialog the click opened, since the page does nothing until then.
async fn answer_dialog(view: &AgentPage) -> Option<String> {
    let dialog = view.held_dialog().await?;
    let leaving = dialog.get("kind").and_then(Value::as_str) == Some("beforeunload");
    view.answer_dialog(leaving, None).await;
    if leaving {
        return None;
    }
    let words: String = dialog
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(300)
        .collect();
    Some(format!(
        "The page asked “{words}”, and Misty said no to it. Tell the person if they have to do this step."
    ))
}

#[allow(dead_code)]
pub(super) fn clicked(done: &Value) -> Result<(), String> {
    if done["tool_error"].is_object() {
        return Err(done["tool_error"]["message"]
            .as_str()
            .unwrap_or("The page couldn't be clicked. Look at it again.")
            .to_owned());
    }
    if done["steps"][0]["ok"] == true {
        Ok(())
    } else {
        Err("The page couldn't be clicked. Look at it again.".to_owned())
    }
}

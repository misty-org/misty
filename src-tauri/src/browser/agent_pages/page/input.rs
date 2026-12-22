//! Real mouse and keyboard input for an agent's page. It reaches the page through Chromium, so it
//! works while the person uses another window, and the person's own input stays locked out.

use super::AgentPage;
use crate::browser::input::native_input::{cursor_script, cursor_target, validate};
use crate::browser::{BrowserAgentExecuteRequest, BrowserSessionState};
use serde_json::{json, Value};
use std::time::Duration;
use tauri::Manager;

#[path = "keys.rs"]
mod keys;
use keys::{editing_command, key, modifier_bits, mouse};

impl AgentPage {
    fn locked(&self) -> bool {
        self.app()
            .state::<BrowserSessionState>()
            .sessions
            .lock()
            .is_ok_and(|sessions| {
                sessions
                    .get(self.id())
                    .is_some_and(|page| page.agent_input_locked)
            })
    }

    async fn ignore_person(&self, ignore: bool) -> Result<Value, String> {
        self.cdp("Input.setIgnoreInputEvents", json!({ "ignore": ignore }))
            .await
    }

    pub(in crate::browser) fn set_locked(&self, locked: bool) {
        let page = self.clone();
        tauri::async_runtime::spawn(async move {
            let _ = page.ignore_person(locked).await;
        });
    }
}

type Authorize<'a> = dyn Fn() -> Result<(), String> + Send + Sync + 'a;

/// Every event is checked again right before it is sent: access can end between two clicks.
async fn send(
    page: &AgentPage,
    authorize: &Authorize<'_>,
    method: &'static str,
    parameters: Value,
) -> Result<(), String> {
    authorize()?;
    let locked = page.locked();
    if locked {
        page.ignore_person(false).await?;
    }
    let result = page.cdp(method, parameters).await;
    if locked {
        let _ = page.ignore_person(true).await;
    }
    result.map(|_| ())
}

pub(in crate::browser) async fn dispatch(
    page: &AgentPage,
    request: &BrowserAgentExecuteRequest,
    input: &Value,
    origin: &str,
    observed: &Value,
    generation: u64,
) -> Result<Value, String> {
    validate(input)?;
    let size = page
        .evaluate("({width: innerWidth, height: innerHeight})".to_owned())
        .await?;
    let side = |from: &Value, key: &str| from[key].as_f64().unwrap_or(0.0);
    let viewport = (side(&size, "width"), side(&size, "height"));
    let seen = &observed["viewport"];
    if (viewport.0 - side(seen, "width")).abs() > 2.0
        || (viewport.1 - side(seen, "height")).abs() > 2.0
    {
        return Err("browser_snapshot_stale: browser viewport resized before native input".into());
    }
    if let Some(script) = cursor_script(input, seen) {
        page.run(script);
        tokio::time::sleep(Duration::from_millis(
            crate::browser::agent_pages::page_agent::CURSOR_GLIDE_MS,
        ))
        .await;
    }
    let authorize = || {
        crate::agents::task_scopes::authorize_scope(
            page.app(),
            &request.scope_id,
            &request.agent_id,
            request.input["__mistyTaskId"].as_str().unwrap_or(""),
        )?;
        let state = page.app().state::<BrowserSessionState>();
        let (id, _) = crate::browser::resolve_agent_page(page.app(), &state, request)?;
        let now = state
            .sessions
            .lock()
            .map_err(|_| "Browser state unavailable")?
            .get(&id)
            .map(|session| session.snapshot_generation);
        if now != Some(generation) {
            return Err("browser_snapshot_stale: browser navigated or observation changed before native input".into());
        }
        if crate::browser::browser_page_origin(&page.url()?) != origin {
            return Err(
                "browser_snapshot_stale: browser origin changed before native input".into(),
            );
        }
        Ok(())
    };
    let editable = observed["editable"].as_bool().unwrap_or(false);
    let mut result = act(page, &authorize, input, viewport, editable).await?;
    if let (Some((x, y)), Some(object)) = (cursor_target(input), result.as_object_mut()) {
        object.insert("cursor".into(), json!({"x": x, "y": y}));
    }
    Ok(result)
}

async fn act(
    page: &AgentPage,
    authorize: &Authorize<'_>,
    action: &Value,
    viewport: (f64, f64),
    editable: bool,
) -> Result<Value, String> {
    let point = |x: &str, y: &str| -> (f64, f64) {
        let fraction = |key: &str| action[key].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
        (
            (fraction(x) * viewport.0).min(viewport.0 - 1.0).max(0.0),
            (fraction(y) * viewport.1).min(viewport.1 - 1.0).max(0.0),
        )
    };
    match action["kind"].as_str().unwrap_or("") {
        "click" => {
            let (x, y) = point("x", "y");
            let right = action["button"] == "right";
            let (button, held) = if right { ("right", 2) } else { ("left", 1) };
            send(
                page,
                authorize,
                "Input.dispatchMouseEvent",
                mouse("mouseMoved", x, y, "none", 0, 0),
            )
            .await?;
            for clicks in 1..=action["clickCount"].as_u64().unwrap_or(1) {
                send(
                    page,
                    authorize,
                    "Input.dispatchMouseEvent",
                    mouse("mousePressed", x, y, button, held, clicks),
                )
                .await?;
                send(
                    page,
                    authorize,
                    "Input.dispatchMouseEvent",
                    mouse("mouseReleased", x, y, button, 0, clicks),
                )
                .await?;
            }
        }
        "drag" => {
            let (from_x, from_y) = point("fromX", "fromY");
            let (to_x, to_y) = point("toX", "toY");
            send(
                page,
                authorize,
                "Input.dispatchMouseEvent",
                mouse("mouseMoved", from_x, from_y, "none", 0, 0),
            )
            .await?;
            send(
                page,
                authorize,
                "Input.dispatchMouseEvent",
                mouse("mousePressed", from_x, from_y, "left", 1, 1),
            )
            .await?;
            for step in 1..=24 {
                let fraction = f64::from(step) / 24.0;
                let (x, y) = (
                    from_x + (to_x - from_x) * fraction,
                    from_y + (to_y - from_y) * fraction,
                );
                send(
                    page,
                    authorize,
                    "Input.dispatchMouseEvent",
                    mouse("mouseMoved", x, y, "left", 1, 0),
                )
                .await?;
                tokio::time::sleep(Duration::from_millis(12)).await;
            }
            send(
                page,
                authorize,
                "Input.dispatchMouseEvent",
                mouse("mouseReleased", to_x, to_y, "left", 0, 1),
            )
            .await?;
        }
        "scroll" => {
            let (x, y) = point("x", "y");
            let mut event = mouse("mouseWheel", x, y, "none", 0, 0);
            event["deltaX"] = action["deltaX"].clone();
            event["deltaY"] = action["deltaY"].clone();
            send(page, authorize, "Input.dispatchMouseEvent", event).await?;
        }
        "type" => {
            let text = action["text"].as_str().unwrap_or_default();
            send(
                page,
                authorize,
                "Input.insertText",
                json!({ "text": text }),
            )
            .await?;
        }
        "key" => {
            let name = action["key"].as_str().unwrap_or_default();
            let spec = key(name).ok_or("Unsupported native browser key")?;
            let bits = modifier_bits(&action["modifiers"]);
            let shortcut = bits & (2 | 4) != 0;
            let mut down = json!({
                "type": if shortcut || spec.text.is_none() { "rawKeyDown" } else { "keyDown" },
                "key": spec.key,
                "code": spec.code,
                "windowsVirtualKeyCode": spec.virtual_key,
                "modifiers": bits,
            });
            if !shortcut {
                if let Some(text) = &spec.text {
                    down["text"] = text.clone().into();
                    down["unmodifiedText"] = text.clone().into();
                }
            } else if editable {
                if let Some(command) = editing_command(name, bits) {
                    down["commands"] = json!([command]);
                }
            }
            send(page, authorize, "Input.dispatchKeyEvent", down).await?;
            let up = json!({
                "type": "keyUp",
                "key": spec.key,
                "code": spec.code,
                "windowsVirtualKeyCode": spec.virtual_key,
                "modifiers": bits,
            });
            send(page, authorize, "Input.dispatchKeyEvent", up).await?;
        }
        _ => return Err("Unsupported native browser action".into()),
    }
    Ok(json!({ "attempted": true, "verified": false, "driver": "cdp" }))
}

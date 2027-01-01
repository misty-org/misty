//! How a call of one of the `computer` tools runs: through the run's gate first (`tool_policy.rs`), then the driver,
//! with Escape watched. Their names and inputs are in the shared list of tools (`misty_agents::tools::ComputerAction`).
//! Coordinates are pixels of the latest screenshot.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use enigo::Button;
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use xcap::Monitor;

use super::driver::{
    action_move, action_scroll, capture_frame, display_info_of, require_accessibility,
    require_screen_recording, screen_recording_granted, DisplayInfo,
};
use super::own_windows;
use super::press_gate::{self, Stop};
use crate::agents::run_control::{
    local_tools::{LocalToolCall, LocalToolOutcome},
    tool_gate::{self, Admission},
    tool_policy::COMPUTER_ACTS,
};

pub(crate) const INSTRUCTIONS: &str = "The computer_ tools see and control the person's real \
computer with Misty's own cursor and visual annotation overlay, which they watch and can stop with \
Escape. Loop: screenshot, act, read the screenshot that comes back. Coordinates are always pixels \
of the latest screenshot of the same display. On macOS, try computer_get_app_state before a \
screenshot for app work: the tree is far cheaper to read and its refs are exact; use a screenshot \
for what the tree doesn't show. When asked to point, highlight, or show where something is without \
clicking, use computer_annotate (label, box, or line) instead of clicking. Use computer_open_app \
for allowlisted apps and folders. When the next few steps are obvious from the screen (click a \
field, type, press enter), send them as one computer_sequence call; never batch a step whose \
target depends on what the previous step shows. If a tool reports a missing permission, stop and \
tell the person. The cursor you see is Misty's: don't click it or work around it.";

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum SequenceAction {
    LeftClick {
        x: f64,
        y: f64,
    },
    RightClick {
        x: f64,
        y: f64,
    },
    DoubleClick {
        x: f64,
        y: f64,
    },
    MouseMove {
        x: f64,
        y: f64,
    },
    Drag {
        from_x: f64,
        from_y: f64,
        to_x: f64,
        to_y: f64,
    },
    Scroll {
        #[serde(default)]
        delta_x: i32,
        #[serde(default)]
        delta_y: i32,
    },
    Type {
        text: String,
    },
    Key {
        key: String,
    },
    Wait {
        ms: u64,
    },
    OpenApp {
        app: String,
    },
}

fn run_sequence_step(action: &SequenceAction, display: Option<u32>) -> Result<String, String> {
    crate::files::agent_ask::hands_off()?;
    let stop = match action {
        SequenceAction::LeftClick { x, y } | SequenceAction::DoubleClick { x, y } => {
            press_gate::at(Some((*x, *y)), display)
        }
        SequenceAction::Key { key } => press_gate::key(key),
        _ => None,
    };
    if let Some(stop) = stop {
        return Err(stop.in_sequence());
    }
    match action {
        SequenceAction::LeftClick { x, y } => {
            own_windows::click(Button::Left, "Left", Some(*x), Some(*y), 1, display)
        }
        SequenceAction::RightClick { x, y } => {
            own_windows::click(Button::Right, "Right", Some(*x), Some(*y), 1, display)
        }
        SequenceAction::DoubleClick { x, y } => {
            own_windows::click(Button::Left, "Double", Some(*x), Some(*y), 2, display)
        }
        SequenceAction::MouseMove { x, y } => action_move(*x, *y, display),
        SequenceAction::Drag {
            from_x,
            from_y,
            to_x,
            to_y,
        } => own_windows::drag((*from_x, *from_y), (*to_x, *to_y), display),
        SequenceAction::Scroll { delta_x, delta_y } => {
            action_scroll(None, None, *delta_x, *delta_y, display)
        }
        SequenceAction::Type { text } => own_windows::type_text(text),
        SequenceAction::Key { key } => own_windows::press_key(key),
        SequenceAction::Wait { ms } => {
            let ms = (*ms).min(10_000);
            std::thread::sleep(Duration::from_millis(ms));
            Ok(format!("Waited {ms} ms."))
        }
        SequenceAction::OpenApp { app } => super::local_commands::open_allowlisted_app(app),
    }
}

fn text_block(text: impl Into<String>) -> Value {
    json!({ "type": "text", "text": text.into() })
}

fn image_block(jpeg: String) -> Value {
    json!({ "type": "image", "data": jpeg, "mimeType": "image/jpeg" })
}

fn error_result(message: impl Into<String>) -> Value {
    json!({ "isError": true, "content": [text_block(message)] })
}

fn action_result(message: String, display: Option<u32>) -> Value {
    std::thread::sleep(Duration::from_millis(250));
    let mut blocks = vec![text_block(message)];
    if screen_recording_granted() {
        match capture_frame(display) {
            Ok(frame) => {
                blocks.push(image_block(frame.jpeg_b64));
                blocks.push(text_block(format!(
                    "The screen after the action ({}×{} px).",
                    frame.width, frame.height
                )));
            }
            Err(error) => blocks.push(text_block(format!(
                "(The screenshot after failed: {error})"
            ))),
        }
    }
    json!({ "content": blocks })
}

fn number(input: &Value, name: &str) -> Option<f64> {
    input.get(name).and_then(Value::as_f64)
}

fn required(input: &Value, name: &str) -> Result<f64, String> {
    number(input, name).ok_or_else(|| format!("{name} is missing."))
}

fn display_of(input: &Value) -> Option<u32> {
    input
        .get("display_id")
        .and_then(Value::as_u64)
        .and_then(|id| u32::try_from(id).ok())
}

fn click(input: &Value, button: Button, label: &str, times: u32) -> Result<Value, String> {
    let display = display_of(input);
    let message = own_windows::click(
        button,
        label,
        number(input, "x"),
        number(input, "y"),
        times,
        display,
    )?;
    Ok(action_result(message, display))
}

/// Whether somebody still waits for a call. The person or the background program may give up on one that has begun.
#[derive(Clone)]
struct Wanted(Arc<AtomicBool>);

impl Wanted {
    fn new() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }

    fn check(&self) -> Result<(), String> {
        if self.0.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err("Nobody waits for this any more, so it stopped here.".into())
        }
    }
}

/// Gives the call up when its waiting side is dropped.
struct Waiting(Wanted);

impl Drop for Waiting {
    fn drop(&mut self) {
        self.0 .0.store(false, Ordering::SeqCst);
    }
}

/// Refuses a call that leaves out what its schema requires.
fn needs(name: &str, input: &Value) -> Result<(), String> {
    let required = name
        .strip_prefix("computer.")
        .and_then(|action| misty_agents::tools::lookup("computer", action))
        .map_or(&[][..], |spec| spec.required_fields);
    match required.iter().find(|field| input[**field].is_null()) {
        Some(field) => Err(format!("{field} is missing.")),
        None => Ok(()),
    }
}

fn run(name: &str, input: &Value, wanted: &Wanted) -> Result<Value, String> {
    wanted.check()?;
    needs(name, input)?;
    if COMPUTER_ACTS.contains(&name) {
        crate::files::agent_ask::hands_off()?;
    }
    let display = display_of(input);
    match name {
        "computer.screenshot" => {
            require_screen_recording()?;
            let frame = capture_frame(display)?;
            Ok(json!({ "content": [
                image_block(frame.jpeg_b64),
                text_block(format!(
                    "Screenshot of {} ({}×{} px image; {}×{} physical px, scale {}).",
                    frame.display.name, frame.width, frame.height,
                    frame.display.width, frame.display.height, frame.display.scale
                )),
            ]}))
        }
        "computer.list_displays" => {
            let monitors =
                Monitor::all().map_err(|error| format!("Couldn't list displays: {error}"))?;
            let infos: Vec<DisplayInfo> = monitors.iter().map(display_info_of).collect();
            let text = serde_json::to_string_pretty(&infos).map_err(|error| error.to_string())?;
            Ok(json!({ "content": [text_block(text)] }))
        }
        "computer.mouse_move" => {
            let message = action_move(required(input, "x")?, required(input, "y")?, display)?;
            Ok(json!({ "content": [text_block(message)] }))
        }
        "computer.left_click" => click(input, Button::Left, "Left", 1),
        "computer.right_click" => click(input, Button::Right, "Right", 1),
        "computer.middle_click" => click(input, Button::Middle, "Middle", 1),
        "computer.double_click" => click(input, Button::Left, "Double", 2),
        "computer.drag" => {
            let message = own_windows::drag(
                (required(input, "from_x")?, required(input, "from_y")?),
                (required(input, "to_x")?, required(input, "to_y")?),
                display,
            )?;
            Ok(action_result(message, display))
        }
        "computer.scroll" => {
            let delta = |name: &str| {
                input
                    .get(name)
                    .and_then(Value::as_i64)
                    .map_or(0, |value| value.clamp(-20, 20) as i32)
            };
            let message = action_scroll(
                number(input, "x"),
                number(input, "y"),
                delta("delta_x"),
                delta("delta_y"),
                display,
            )?;
            Ok(action_result(message, display))
        }
        "computer.type_text" => {
            let text = input["text"].as_str().ok_or("text is missing.")?;
            Ok(action_result(own_windows::type_text(text)?, display))
        }
        "computer.press_key" => {
            let key = input["key"].as_str().ok_or("key is missing.")?;
            Ok(action_result(own_windows::press_key(key)?, display))
        }
        "computer.get_app_state" => {
            require_accessibility()?;
            own_windows::not_in_front()?;
            Ok(json!({ "content": [text_block(super::ax::app_state()?)] }))
        }
        "computer.press_element" | "computer.set_element_value" => {
            require_accessibility()?;
            let state = input["state"].as_str().ok_or("state is missing.")?;
            let element = input["ref"]
                .as_u64()
                .and_then(|id| usize::try_from(id).ok())
                .ok_or("ref is missing.")?;
            let message = if name == "computer.press_element" {
                super::ax::press(state, element)?
            } else {
                let value = input["value"].as_str().ok_or("value is missing.")?;
                super::ax::set_value(state, element, value)?
            };
            Ok(action_result(message, None))
        }
        "computer.wait" => {
            let ms = input["ms"].as_u64().unwrap_or(0).min(10_000);
            std::thread::sleep(Duration::from_millis(ms));
            Ok(action_result(format!("Waited {ms} ms."), None))
        }
        "computer.annotate" => {
            let kind_raw = input["kind"].as_str().unwrap_or("");
            let kind = super::annotations::AnnotationKind::parse(kind_raw)
                .ok_or_else(|| format!("Unsupported drawing kind \"{kind_raw}\"."))?;
            let x = required(input, "x")?;
            let y = required(input, "y")?;
            let clear_previous = input["clear_previous"].as_bool().unwrap_or(true);
            let keep = input["keep"].as_bool().unwrap_or(false);
            let anchor = input["anchor"].as_bool().unwrap_or(true);
            let sketchy = input["sketchy"].as_bool().unwrap_or(false);
            let step = input["step"].as_u64().and_then(|n| u32::try_from(n).ok());
            let message = super::annotations::add_from_frame(super::annotations::DrawInput {
                kind,
                x,
                y,
                width: number(input, "width"),
                height: number(input, "height"),
                radius: number(input, "radius"),
                to_x: number(input, "to_x"),
                to_y: number(input, "to_y"),
                step,
                color: input["color"].as_str().map(str::to_string),
                text: input["text"].as_str().map(str::to_string),
                svg: input["svg"].as_str().map(str::to_string),
                latex: input["latex"].as_str().map(str::to_string),
                clip_rect: None,
                anchor,
                sketchy,
                clear_previous,
                keep,
                display_id: display,
            })?;
            Ok(json!({ "content": [text_block(message)] }))
        }
        "computer.clear_annotations" => {
            super::annotations::clear();
            Ok(json!({ "content": [text_block("Cleared screen drawings.")] }))
        }
        "computer.show_diagram" => {
            let title = input["title"].as_str().unwrap_or("Diagram").to_string();
            let mermaid = input["mermaid"]
                .as_str()
                .ok_or("mermaid is missing.")?
                .to_string();
            let sketch = input["sketch"].as_bool().unwrap_or(false);
            let caption = input["caption"].as_str().map(str::to_string);
            let msg = super::rich_card::show(super::rich_card::RichCardPayload::Diagram {
                title,
                mermaid,
                sketch,
                caption,
            })?;
            Ok(json!({ "content": [text_block(msg)] }))
        }
        "computer.show_image" => {
            let title = input["title"].as_str().unwrap_or("Image").to_string();
            let data_url = if let Some(raw) = input["data_url"].as_str() {
                super::rich_card::validate_image_data_url(raw)?
            } else if let Some(path) = input["path"].as_str() {
                super::rich_card::load_local_image_as_data_url(path)?
            } else {
                return Err("Provide either `data_url` or `path`.".into());
            };
            let caption = input["caption"].as_str().map(str::to_string);
            let msg = super::rich_card::show(super::rich_card::RichCardPayload::Image {
                title,
                data_url,
                caption,
            })?;
            Ok(json!({ "content": [text_block(msg)] }))
        }
        "computer.show_3d" => {
            let title = input["title"].as_str().unwrap_or("3D Model").to_string();
            let spec: super::rich_card::Scene3dSpec = serde_json::from_value(input["spec"].clone())
                .map_err(|e| format!("Invalid 3D scene spec: {e}"))?;
            let caption = input["caption"].as_str().map(str::to_string);
            let msg = super::rich_card::show(super::rich_card::RichCardPayload::Scene3d {
                title,
                spec,
                caption,
            })?;
            Ok(json!({ "content": [text_block(msg)] }))
        }
        "computer.dismiss_card" => {
            super::rich_card::dismiss();
            Ok(json!({ "content": [text_block("Closed Buddy card.")] }))
        }
        "computer.say" => {
            let text = input["text"].as_str().ok_or("text is missing.")?;
            if super::bar::speak_replies_enabled() {
                super::speech_reply::speak(text);
                Ok(json!({ "content": [text_block("Spoke reply.")] }))
            } else {
                Ok(json!({ "content": [text_block("Spoken replies are off (shown as text).")] }))
            }
        }
        "computer.open_app" => {
            let app = input["app"].as_str().ok_or("app is missing.")?;
            let message = super::local_commands::open_allowlisted_app(app)?;
            Ok(action_result(message, display))
        }
        "computer.sequence" => {
            require_accessibility()?;
            let actions: Vec<SequenceAction> = serde_json::from_value(input["actions"].clone())
                .map_err(|error| format!("The actions aren't valid: {error}"))?;
            if actions.is_empty() {
                return Err("Give at least one action.".into());
            }
            if actions.len() > 32 {
                return Err("That's too many actions (at most 32). Split the batch.".into());
            }
            let mut done = Vec::new();
            for (index, action) in actions.iter().enumerate() {
                match wanted
                    .check()
                    .and_then(|()| run_sequence_step(action, display))
                {
                    Ok(message) => done.push(format!("{}. {message}", index + 1)),
                    Err(error) => {
                        return Err(format!(
                            "Step {} failed: {error}\nSteps done:\n{}",
                            index + 1,
                            done.join("\n")
                        ));
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let summary = format!("Ran {} actions:\n{}", done.len(), done.join("\n"));
            if input["screenshot_after"] == false {
                return Ok(json!({ "content": [text_block(summary)] }));
            }
            Ok(action_result(summary, display))
        }
        other => Err(format!("There is no tool named {other}.")),
    }
}

/// Carries out one call. `owner_agreed` when the owner has already said yes to exactly this one.
pub(crate) async fn call(
    app: &AppHandle,
    run_id: &str,
    name: &str,
    arguments: Value,
    owner_agreed: bool,
) -> Value {
    if !is_tool(name) {
        return error_result(format!("There is no tool named {name}."));
    }
    let store = app
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let facts = tool_gate::facts_of_run(app, run_id).await;
    let call = LocalToolCall {
        run_id: run_id.to_string(),
        call_id: format!("mcp_{}", uuid::Uuid::new_v4().simple()),
        turn: 0,
        name: name.to_owned(),
        input: arguments,
    };
    let input = match tool_gate::admit(&store, &facts, &call) {
        Admission::Run(input) => input,
        Admission::Done(LocalToolOutcome::Rejected { code, message }) => {
            return error_result(format!("{message} ({code})"));
        }
        Admission::Done(LocalToolOutcome::Result(value)) => {
            return json!({ "content": [text_block(value.to_string())] });
        }
    };
    // What Buddy's own mode allows, and its preview of a dry run.
    if run_id.starts_with(super::bar::RUN_PREFIX) {
        if let Some(preview_or_err) = super::bar::gate_mcp_tool(name, &input) {
            return match preview_or_err {
                Ok(preview) => json!({ "content": [text_block(preview)] }),
                Err(reason) => error_result(reason),
            };
        }
    }
    let (pressed, with) = (name.to_owned(), input.clone());
    let stop =
        tauri::async_runtime::spawn_blocking(move || press_gate::check(&pressed, &with)).await;
    match stop {
        Ok(None) => {}
        Ok(Some(_)) if owner_agreed => {}
        Ok(Some(Stop { kind, what })) => {
            if let Some(LocalToolOutcome::Rejected { code, message }) =
                tool_gate::ask_before_press(app, &facts, kind, &what).await
            {
                return error_result(format!("{message} ({code})"));
            }
        }
        Err(error) => return error_result(format!("The action didn't finish: {error}")),
    }
    if !press_gate::takes_screen(run_id) {
        return error_result(
            "Another agent is using the screen now. Do other work, and try again in half a minute."
                .to_owned(),
        );
    }
    let (owner, name) = (run_id.to_string(), name.to_owned());
    let wanted = Wanted::new();
    let _waiting = Waiting(wanted.clone());
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        super::acting(&owner, || run(&name, &input, &wanted))
    })
    .await;
    match outcome {
        Ok(Ok(result)) => result,
        Ok(Err(message)) => error_result(message),
        Err(error) => error_result(format!("The action didn't finish: {error}")),
    }
}

/// Whether this is one of the `computer` tools, under the app's own name such as `computer.left_click`.
pub(crate) fn is_tool(name: &str) -> bool {
    name.strip_prefix("computer.")
        .is_some_and(|action| misty_agents::tools::lookup("computer", action).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_in_the_list_has_a_rule_and_a_way_to_run() {
        use crate::agents::run_control::tool_policy::{COMPUTER_ACTS, COMPUTER_READS};
        let mut known = 0;
        for spec in misty_agents::tools::catalog()
            .iter()
            .filter(|spec| spec.domain == "computer")
        {
            let name = spec.full_name();
            assert!(is_tool(&name));
            let list = if spec.read_only() {
                COMPUTER_READS
            } else {
                COMPUTER_ACTS
            };
            assert!(list.contains(&name.as_str()), "{name}");
            known += 1;
        }
        assert_eq!(known, COMPUTER_ACTS.len() + COMPUTER_READS.len());
        assert!(!is_tool("computer.explode"));
        assert!(!is_tool("computer_left_click"));
        assert!(!is_tool("files.read"));
    }

    #[test]
    fn a_sequence_is_read_as_tagged_steps() {
        let actions: Vec<SequenceAction> = serde_json::from_value(json!([
            {"type": "left_click", "x": 100.0, "y": 200.0},
            {"type": "type", "text": "hello"},
            {"type": "key", "key": "cmd+enter"},
            {"type": "wait", "ms": 300},
        ]))
        .unwrap();
        assert_eq!(actions.len(), 4);
        assert!(serde_json::from_value::<SequenceAction>(json!({"type": "explode"})).is_err());
        assert!(run_sequence_step(&SequenceAction::Wait { ms: 1 }, None).is_ok());
    }
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod more_tests;

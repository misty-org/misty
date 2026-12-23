//! The computer tools as an engine sees them through Misty's MCP server (`engines/mcp.rs`), and
//! how one call runs: through the run's gate first (`tool_policy.rs`, under Misty's own names such
//! as `computer.left_click`), then the driver, with Escape watched. The action vocabulary follows
//! the screen coordinate convention: coordinates are pixels of the latest screenshot.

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

const DISPLAY: &str = "Display id from computer_list_displays; omit for the main display.";

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": required,
        "properties": properties,
    })
}

fn point_schema(optional: bool) -> Value {
    let properties = json!({
        "x": { "type": "number", "description": "Horizontal position in screenshot pixels (0 is the left edge)." },
        "y": { "type": "number", "description": "Vertical position in screenshot pixels (0 is the top edge)." },
        "display_id": { "type": "integer", "description": DISPLAY },
    });
    schema(properties, if optional { &[] } else { &["x", "y"] })
}

fn tool(name: &str, description: &str, input: Value, read_only: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input,
        "annotations": { "readOnlyHint": read_only, "openWorldHint": false },
    })
}

pub(crate) fn offered() -> Vec<Value> {
    let display_only = schema(
        json!({ "display_id": { "type": "integer", "description": DISPLAY } }),
        &[],
    );
    let element = json!({
        "state": { "type": "string", "description": "state_id from computer_get_app_state (such as \"s3\"); a stale one is refused." },
        "ref": { "type": "integer", "description": "The element's ref from the tree: the number in brackets, such as [4]." },
    });
    let mut element_value = element.clone();
    element_value["value"] =
        json!({ "type": "string", "description": "The value to write into the field." });
    vec![
        tool("computer_screenshot", "Capture a screenshot of a display. Returns a JPEG; every coordinate the other tools take is in its pixels.", display_only.clone(), true),
        tool("computer_list_displays", "List the connected displays with their ids, sizes and scale factors.", schema(json!({}), &[]), true),
        tool("computer_mouse_move", "Move the cursor to a point, in screenshot pixels.", point_schema(false), false),
        tool("computer_left_click", "Left-click at a point (screenshot pixels), or where the cursor is when x and y are left out.", point_schema(true), false),
        tool("computer_right_click", "Right-click at a point (screenshot pixels), or where the cursor is when x and y are left out.", point_schema(true), false),
        tool("computer_middle_click", "Middle-click at a point (screenshot pixels), or where the cursor is when x and y are left out.", point_schema(true), false),
        tool("computer_double_click", "Double-click at a point (screenshot pixels), or where the cursor is when x and y are left out.", point_schema(true), false),
        tool("computer_drag", "Drag with the left button from one point to another (screenshot pixels).", schema(json!({
            "from_x": { "type": "number" }, "from_y": { "type": "number" },
            "to_x": { "type": "number" }, "to_y": { "type": "number" },
            "display_id": { "type": "integer", "description": DISPLAY },
        }), &["from_x", "from_y", "to_x", "to_y"]), false),
        tool("computer_scroll", "Scroll the wheel, optionally over a point first (screenshot pixels). A positive delta_y scrolls content down.", schema(json!({
            "x": { "type": "number" }, "y": { "type": "number" },
            "delta_x": { "type": "integer", "description": "Horizontal notches, at most 20 either way." },
            "delta_y": { "type": "integer", "description": "Vertical notches, at most 20 either way." },
            "display_id": { "type": "integer", "description": DISPLAY },
        }), &[]), false),
        tool("computer_type_text", "Type text where the keyboard focus is. Any Unicode works; this clicks nothing first.", schema(json!({
            "text": { "type": "string", "maxLength": 4096 },
            "display_id": { "type": "integer", "description": DISPLAY },
        }), &["text"]), false),
        tool("computer_press_key", "Press a key or chord: \"enter\", \"tab\", \"esc\", \"backspace\", \"delete\", arrows, \"f1\" to \"f12\", or chords such as \"cmd+c\", \"ctrl+shift+t\" or \"alt+tab\".", schema(json!({
            "key": { "type": "string" },
            "display_id": { "type": "integer", "description": DISPLAY },
        }), &["key"]), false),
        tool("computer_get_app_state", "Read the frontmost app's accessibility tree (macOS): a short text snapshot of its controls (role, label, position, actions) with refs for computer_press_element and computer_set_element_value. Much cheaper than a screenshot; try it first for app work.", schema(json!({}), &[]), true),
        tool("computer_press_element", "Press an accessibility element by its ref from computer_get_app_state. Exact, with no pixel coordinates.", schema(element, &["state", "ref"]), false),
        tool("computer_set_element_value", "Set a text field's value by its ref from computer_get_app_state, with no click and no typing.", schema(element_value, &["state", "ref", "value"]), false),
        tool("computer_wait", "Wait for the screen to settle (after opening an app, say), then take a fresh screenshot.", schema(json!({
            "ms": { "type": "integer", "minimum": 0, "maximum": 10000 },
        }), &["ms"]), true),
        tool("computer_annotate", "Draw Buddy visual guidance on the screen (\"label\" beacon, \"box\" frame, \"highlight\" marker, \"circle\", \"ellipse\", \"line\", \"arrow\", numbered \"step\" badge, floating \"card\", \"math\" LaTeX equation via KaTeX, or sanitized \"svg\" vector diagram). Never clicks or acts. Coordinates are in screenshot pixels.", schema(json!({
            "kind": { "type": "string", "enum": ["label", "box", "highlight", "circle", "ellipse", "line", "arrow", "step", "card", "math", "svg"], "description": "Visual drawing shape." },
            "x": { "type": "number", "description": "Horizontal position in screenshot pixels." },
            "y": { "type": "number", "description": "Vertical position in screenshot pixels." },
            "width": { "type": "number", "description": "Width in screenshot pixels (for box, highlight, ellipse, svg)." },
            "height": { "type": "number", "description": "Height in screenshot pixels (for box, highlight, ellipse, svg)." },
            "radius": { "type": "number", "description": "Radius in screenshot pixels (for circle)." },
            "to_x": { "type": "number", "description": "Endpoint X in screenshot pixels (for line, arrow)." },
            "to_y": { "type": "number", "description": "Endpoint Y in screenshot pixels (for line, arrow)." },
            "step": { "type": "integer", "minimum": 1, "maximum": 99, "description": "Step number (for kind=\"step\")." },
            "color": { "type": "string", "enum": ["blue", "red", "green", "amber", "orange", "violet", "teal", "pink"], "description": "Optional semantic highlight color." },
            "text": { "type": "string", "maxLength": 2000, "description": "Callout label, card text, or math formula fallback." },
            "latex": { "type": "string", "maxLength": 2000, "description": "LaTeX equation rendered via KaTeX (for kind=\"math\")." },
            "svg": { "type": "string", "maxLength": 24000, "description": "Sanitized inline SVG markup (for kind=\"svg\")." },
            "dom_selector": { "type": "string", "maxLength": 256, "description": "Optional CSS selector for Tier 2 browser scroll-locking." },
            "sketchy": { "type": "boolean", "description": "Optional hand-drawn sketch stroke styling (default false)." },
            "anchor": { "type": "boolean", "description": "Keep drawing anchored to the target UI element/window while scrolling (default true)." },
            "keep": { "type": "boolean", "description": "Keep visible longer than the default 6 s fade (default false)." },
            "clear_previous": { "type": "boolean", "description": "Clear earlier drawings first (default true)." },
            "display_id": { "type": "integer", "description": DISPLAY },
        }), &["kind", "x", "y"]), true),
        tool("computer_clear_annotations", "Clear all active Buddy drawings, labels, equations, and highlights from the screen.", schema(json!({}), &[]), true),
        tool("computer_show_diagram", "Open a floating draggable card rendering a Mermaid diagram (flowchart, sequence, class, state, erDiagram) with optional Excalidraw sketch toggle.", schema(json!({
            "title": { "type": "string", "maxLength": 120 },
            "mermaid": { "type": "string", "maxLength": 16000 },
            "sketch": { "type": "boolean", "description": "Render in Excalidraw hand-drawn style (default false)." },
            "caption": { "type": "string", "maxLength": 300 },
        }), &["title", "mermaid"]), true),
        tool("computer_show_image", "Open a floating draggable card showing a rendered raster image (PNG/JPEG/WebP/GIF data URL or local file path).", schema(json!({
            "title": { "type": "string", "maxLength": 120 },
            "data_url": { "type": "string", "description": "Base64 data:image/(png|jpeg|webp|gif) URL." },
            "path": { "type": "string", "description": "Optional absolute path to a local PNG/JPEG/WebP/GIF file." },
            "caption": { "type": "string", "maxLength": 300 },
        }), &["title"]), true),
        tool("computer_show_3d", "Open an interactive draggable 3D card using a validated Three.js Scene Spec JSON (orbit, explode slider, click-a-part to ask). Zero arbitrary JS.", schema(json!({
            "title": { "type": "string", "maxLength": 120 },
            "spec": { "type": "object", "description": "Validated Scene3dSpec JSON: { camera: [x,y,z], autoRotate?, explodeEnabled?, objects: [{ id, label, description?, shape: { type: 'box'|'sphere'|'cylinder'|'cone'|'torus'|'plane'|'tube', ... }, position, rotation, scale, color, explodeOffset?, spinY? }] }" },
            "caption": { "type": "string", "maxLength": 300 },
        }), &["title", "spec"]), true),
        tool("computer_dismiss_card", "Close and destroy the floating Buddy diagram/image/3D card window.", schema(json!({}), &[]), true),
        tool("computer_say", "Speak a short helpful reply out loud on-device when the user has Speak replies turned on (no-op when muted; never acts).", schema(json!({
            "text": { "type": "string", "maxLength": 500, "description": "Short spoken reply." },
        }), &["text"]), true),
        tool("computer_open_app", "Open an allowlisted desktop application or standard user folder (calendar, mail, calculator, notes, files, browser, settings, music, camera, spotify, chrome, slack, terminal, messages, photos, desktop, downloads, documents, pictures, videos).", schema(json!({
            "app": { "type": "string", "description": "Allowlisted app or folder name." },
        }), &["app"]), false),
        tool("computer_sequence", "Run several actions in one call (clicks, typing, keys, scrolls, drags, waits). Much faster than one call each: plan the steps from one screenshot, and only the last screenshot comes back. Stops at the first step that fails.", schema(json!({
            "actions": {
                "type": "array",
                "maxItems": 32,
                "items": {
                    "type": "object",
                    "required": ["type"],
                    "properties": {
                        "type": { "type": "string", "enum": ["left_click", "right_click", "double_click", "mouse_move", "drag", "scroll", "type", "key", "wait", "open_app"] },
                        "x": { "type": "number" }, "y": { "type": "number" },
                        "from_x": { "type": "number" }, "from_y": { "type": "number" },
                        "to_x": { "type": "number" }, "to_y": { "type": "number" },
                        "delta_x": { "type": "integer" }, "delta_y": { "type": "integer" },
                        "text": { "type": "string" }, "key": { "type": "string" },
                        "app": { "type": "string" },
                        "ms": { "type": "integer" },
                    },
                },
            },
            "screenshot_after": { "type": "boolean", "description": "Attach a screenshot after the last action (default true)." },
            "display_id": { "type": "integer", "description": DISPLAY },
        }), &["actions"]), false),
    ]
}

pub(crate) fn misty_name(wire: &str) -> Option<String> {
    let action = wire.strip_prefix("computer_")?;
    offered()
        .iter()
        .any(|tool| tool["name"] == wire)
        .then(|| format!("computer.{action}"))
}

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

fn run(name: &str, input: &Value) -> Result<Value, String> {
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
                dom_selector: input["dom_selector"].as_str().map(str::to_string),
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
                match run_sequence_step(action, display) {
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

pub(crate) async fn call(app: &AppHandle, run_id: &str, wire: &str, arguments: Value) -> Value {
    let Some(name) = misty_name(wire) else {
        return error_result(format!("There is no tool named {wire}."));
    };
    let store = app
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let facts = tool_gate::facts_of_run(app, run_id).await;
    let call = LocalToolCall {
        run_id: run_id.to_string(),
        call_id: format!("mcp_{}", uuid::Uuid::new_v4().simple()),
        turn: 0,
        name: name.clone(),
        input: arguments,
    };
    let input = match tool_gate::admit(app, &store, &facts, &call).await {
        Admission::Run(input) => input,
        Admission::Done(LocalToolOutcome::Rejected { code, message }) => {
            return error_result(format!("{message} ({code})"));
        }
        Admission::Done(LocalToolOutcome::Result(value)) => {
            return json!({ "content": [text_block(value.to_string())] });
        }
    };
    let owner = run_id.to_string();
    // Buddy safety & dry-run enforcement for Buddy runs.
    if run_id.starts_with(super::bar::RUN_PREFIX) {
        if let Some(preview_or_err) = super::bar::gate_mcp_tool(&name, &input) {
            return match preview_or_err {
                Ok(preview) => json!({ "content": [text_block(preview)] }),
                Err(reason) => error_result(reason),
            };
        }
    }
    let outcome =
        tauri::async_runtime::spawn_blocking(move || super::acting(&owner, || run(&name, &input)))
            .await;
    match outcome {
        Ok(Ok(result)) => result,
        Ok(Err(message)) => error_result(message),
        Err(error) => error_result(format!("The action didn't finish: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offered_tool_maps_to_a_gated_name() {
        use crate::agents::run_control::tool_policy::{COMPUTER_ACTS, COMPUTER_READS};
        for tool in offered() {
            let wire = tool["name"].as_str().unwrap();
            let name = misty_name(wire).unwrap();
            assert!(
                COMPUTER_ACTS.contains(&name.as_str()) || COMPUTER_READS.contains(&name.as_str()),
                "{name} isn't in tool_policy.rs"
            );
        }
        assert_eq!(misty_name("computer_explode"), None);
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

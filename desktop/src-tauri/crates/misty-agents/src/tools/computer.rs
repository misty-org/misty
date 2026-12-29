//! What Buddy sees and does on its owner's screen, and the input each tool takes. Only Buddy's runs are offered these.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const DISPLAY: &str = "Display id from computer_list_displays; omit for the main display.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ComputerAction {
    Screenshot,
    ListDisplays,
    GetAppState,
    Wait,
    Annotate,
    ClearAnnotations,
    ShowDiagram,
    ShowImage,
    #[serde(rename = "Show3d")]
    Show3D,
    DismissCard,
    Say,
    MouseMove,
    LeftClick,
    RightClick,
    MiddleClick,
    DoubleClick,
    Drag,
    Scroll,
    TypeText,
    PressKey,
    PressElement,
    SetElementValue,
    OpenApp,
    Sequence,
}

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": required,
        "properties": properties,
    })
}

fn point(required: &[&str]) -> Value {
    let properties = json!({
        "x": { "type": "number", "description": "Horizontal position in screenshot pixels (0 is the left edge)." },
        "y": { "type": "number", "description": "Vertical position in screenshot pixels (0 is the top edge)." },
        "display_id": { "type": "integer", "description": DISPLAY },
    });
    schema(properties, required)
}

fn element() -> Value {
    json!({
        "state": { "type": "string", "description": "state_id from computer_get_app_state (such as \"s3\"); a stale one is refused." },
        "ref": { "type": "integer", "description": "The element's ref from the tree: the number in brackets, such as [4]." },
    })
}

impl ComputerAction {
    /// The app's own name for it, which `AppAsk::DesktopTool` carries.
    pub const fn tool(self) -> &'static str {
        match self {
            Self::Screenshot => "computer.screenshot",
            Self::ListDisplays => "computer.list_displays",
            Self::GetAppState => "computer.get_app_state",
            Self::Wait => "computer.wait",
            Self::Annotate => "computer.annotate",
            Self::ClearAnnotations => "computer.clear_annotations",
            Self::ShowDiagram => "computer.show_diagram",
            Self::ShowImage => "computer.show_image",
            Self::Show3D => "computer.show_3d",
            Self::DismissCard => "computer.dismiss_card",
            Self::Say => "computer.say",
            Self::MouseMove => "computer.mouse_move",
            Self::LeftClick => "computer.left_click",
            Self::RightClick => "computer.right_click",
            Self::MiddleClick => "computer.middle_click",
            Self::DoubleClick => "computer.double_click",
            Self::Drag => "computer.drag",
            Self::Scroll => "computer.scroll",
            Self::TypeText => "computer.type_text",
            Self::PressKey => "computer.press_key",
            Self::PressElement => "computer.press_element",
            Self::SetElementValue => "computer.set_element_value",
            Self::OpenApp => "computer.open_app",
            Self::Sequence => "computer.sequence",
        }
    }

    pub fn input_schema(self) -> Value {
        match self {
            Self::Screenshot => schema(
                json!({ "display_id": { "type": "integer", "description": DISPLAY } }),
                &[],
            ),
            Self::ListDisplays | Self::GetAppState | Self::ClearAnnotations | Self::DismissCard => {
                schema(json!({}), &[])
            }
            Self::Wait => schema(
                json!({ "ms": { "type": "integer", "minimum": 0, "maximum": 10000 } }),
                &["ms"],
            ),
            Self::MouseMove => point(&["x", "y"]),
            Self::LeftClick | Self::RightClick | Self::MiddleClick | Self::DoubleClick => {
                point(&[])
            }
            Self::Drag => schema(
                json!({
                    "from_x": { "type": "number" }, "from_y": { "type": "number" },
                    "to_x": { "type": "number" }, "to_y": { "type": "number" },
                    "display_id": { "type": "integer", "description": DISPLAY },
                }),
                &["from_x", "from_y", "to_x", "to_y"],
            ),
            Self::Scroll => schema(
                json!({
                    "x": { "type": "number" }, "y": { "type": "number" },
                    "delta_x": { "type": "integer", "description": "Horizontal notches, at most 20 either way." },
                    "delta_y": { "type": "integer", "description": "Vertical notches, at most 20 either way." },
                    "display_id": { "type": "integer", "description": DISPLAY },
                }),
                &[],
            ),
            Self::TypeText => schema(
                json!({
                    "text": { "type": "string", "maxLength": 4096 },
                    "display_id": { "type": "integer", "description": DISPLAY },
                }),
                &["text"],
            ),
            Self::PressKey => schema(
                json!({
                    "key": { "type": "string" },
                    "display_id": { "type": "integer", "description": DISPLAY },
                }),
                &["key"],
            ),
            Self::PressElement => schema(element(), &["state", "ref"]),
            Self::SetElementValue => {
                let mut properties = element();
                properties["value"] = json!({ "type": "string", "description": "The value to write into the field." });
                schema(properties, &["state", "ref", "value"])
            }
            Self::OpenApp => schema(
                json!({ "app": { "type": "string", "description": "Allowlisted app or folder name." } }),
                &["app"],
            ),
            Self::Say => schema(
                json!({ "text": { "type": "string", "maxLength": 500, "description": "Short spoken reply." } }),
                &["text"],
            ),
            Self::Annotate => annotate(),
            Self::ShowDiagram => schema(
                json!({
                    "title": { "type": "string", "maxLength": 120 },
                    "mermaid": { "type": "string", "maxLength": 16000 },
                    "sketch": { "type": "boolean", "description": "Render in Excalidraw hand-drawn style (default false)." },
                    "caption": { "type": "string", "maxLength": 300 },
                }),
                &["title", "mermaid"],
            ),
            Self::ShowImage => schema(
                json!({
                    "title": { "type": "string", "maxLength": 120 },
                    "data_url": { "type": "string", "description": "Base64 data:image/(png|jpeg|webp|gif) URL." },
                    "path": { "type": "string", "description": "Optional absolute path to a local PNG/JPEG/WebP/GIF file." },
                    "caption": { "type": "string", "maxLength": 300 },
                }),
                &["title"],
            ),
            Self::Show3D => schema(
                json!({
                    "title": { "type": "string", "maxLength": 120 },
                    "spec": { "type": "object", "description": "Validated Scene3dSpec JSON: { camera: [x,y,z], autoRotate?, explodeEnabled?, objects: [{ id, label, description?, shape: { type: 'box'|'sphere'|'cylinder'|'cone'|'torus'|'plane'|'tube', ... }, position, rotation, scale, color, explodeOffset?, spinY? }] }" },
                    "caption": { "type": "string", "maxLength": 300 },
                }),
                &["title", "spec"],
            ),
            Self::Sequence => sequence(),
        }
    }
}

fn annotate() -> Value {
    schema(
        json!({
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
        }),
        &["kind", "x", "y"],
    )
}

fn sequence() -> Value {
    schema(
        json!({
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
        }),
        &["actions"],
    )
}

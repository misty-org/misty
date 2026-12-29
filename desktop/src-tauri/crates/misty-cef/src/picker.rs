//! Design Mode element-to-chat picker over CDP (`Overlay.setInspectMode`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedElement {
    pub tag_name: String,
    pub selector: String,
    pub outer_html: String,
    pub text_preview: String,
    pub url: String,
    pub bounding_box: [f64; 4],
    pub computed_styles: Vec<(String, String)>,
}

/// CDP command payload to enable Chromium's native element inspect overlay.
pub fn enable_inspect_mode_command(id: u64) -> Value {
    json!({
        "id": id,
        "method": "Overlay.setInspectMode",
        "params": {
            "mode": "searchForNode",
            "highlightConfig": {
                "showInfo": true,
                "showStyles": true,
                "contentColor": { "r": 111, "g": 168, "b": 220, "a": 0.45 },
                "paddingColor": { "r": 147, "g": 196, "b": 125, "a": 0.35 },
                "borderColor": { "r": 255, "g": 229, "b": 153, "a": 0.55 },
                "marginColor": { "r": 246, "g": 178, "b": 107, "a": 0.45 }
            }
        }
    })
}

/// CDP command payload to disable the element inspect overlay.
pub fn disable_inspect_mode_command(id: u64) -> Value {
    json!({
        "id": id,
        "method": "Overlay.setInspectMode",
        "params": {
            "mode": "none"
        }
    })
}

/// Format a picked element as a concise context block for Misty's agent composer.
pub fn format_element_for_composer(element: &PickedElement) -> String {
    let styles = element
        .computed_styles
        .iter()
        .take(8)
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        "Selected element on {url}:\n- Selector: `{selector}` (`<{tag}>`)\n- Bounds: [{x:.0}, {y:.0}, {w:.0}x{h:.0}]\n- Styles: {styles}\n```html\n{html}\n```",
        url = element.url,
        selector = element.selector,
        tag = element.tag_name,
        x = element.bounding_box[0],
        y = element.bounding_box[1],
        w = element.bounding_box[2],
        h = element.bounding_box[3],
        html = element.outer_html.chars().take(1200).collect::<String>(),
    )
}

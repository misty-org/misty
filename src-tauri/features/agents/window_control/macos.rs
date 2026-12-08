use serde_json::Value;

mod autopilot;
pub(crate) use autopilot::{capture as autopilot_capture, focus_reason, hide_cursor};

pub(crate) fn autopilot_action(input: &Value) -> Value {
    match objc2::MainThreadMarker::new() {
        Some(mtm) => autopilot::action(mtm, input),
        None => crate::agents::macos_screen::support::error_json(
            "Misty window control must run on the main thread",
        ),
    }
}

pub(crate) fn decode(value: Value) -> Result<Value, String> {
    if let Some(error) = value["error"].as_str() {
        return Err(error.into());
    }
    Ok(value)
}

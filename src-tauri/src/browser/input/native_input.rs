use serde_json::Value;

pub(in crate::browser) fn validate(input: &Value) -> Result<(), String> {
    misty_page_runtime::validate_native_input(input)
}

pub(in crate::browser) fn cursor_target(input: &Value) -> Option<(f64, f64)> {
    let (x, y) = match input["kind"].as_str()? {
        "click" | "scroll" | "move" => ("x", "y"),
        "drag" => ("toX", "toY"),
        _ => return None,
    };
    Some((input[x].as_f64()?, input[y].as_f64()?))
}

pub(in crate::browser) fn cursor_script(input: &Value, viewport: &Value) -> Option<String> {
    let (x, y) = match input["kind"].as_str()? {
        "drag" => (input["fromX"].as_f64()?, input["fromY"].as_f64()?),
        _ => cursor_target(input)?,
    };
    let (width, height) = (viewport["width"].as_f64()?, viewport["height"].as_f64()?);
    Some(format!(
        "{}\nwindow[Symbol.for('misty.browser.agent.cursor')]?.move({:.1},{:.1},{{hold:true}});",
        misty_page_runtime::browser::AGENT_CURSOR,
        x * width,
        y * height
    ))
}

#[cfg(test)]
mod tests;

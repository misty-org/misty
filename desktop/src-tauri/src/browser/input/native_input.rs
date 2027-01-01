use serde_json::Value;

pub(in crate::browser) fn validate(_input: &Value) -> Result<(), String> {
    Err("Page runtime removed; migrate browser actions to CDP browser-harness.".to_owned())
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
    Some(crate::browser::agent_pages::cursor::move_script(
        x * width,
        y * height,
        true,
    ))
}

#[cfg(test)]
mod tests;

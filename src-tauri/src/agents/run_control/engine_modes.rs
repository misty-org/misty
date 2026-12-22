use crate::engines::modes::{self, EngineMode, ModeKind};
use crate::engines::Engine;

pub(crate) fn of_request(body: &serde_json::Value) -> Option<EngineMode> {
    let text = |name: &str| {
        body.get(name)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
    };
    let engine = body["engine"]["id"].as_str().unwrap_or("");
    modes::chosen(
        &modes::offered_by_id(engine),
        text("engine_mode"),
        legacy_kind(body),
    )
    .ok()
    .copied()
}

fn legacy_kind(body: &serde_json::Value) -> Option<ModeKind> {
    let text = |name: &str| {
        body.get(name)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
    };
    let chat = !text("conversation_id").is_empty();
    let mut collaboration = text("collaboration_mode");
    if collaboration.is_empty() && chat {
        collaboration = body["collaboration"]["mode"].as_str().unwrap_or("").trim();
    }
    if collaboration == "plan" && chat {
        return Some(ModeKind::Plans);
    }
    ModeKind::of_legacy(text("permission_mode"))
}

pub(crate) fn launch_for(
    engine: &dyn Engine,
    body: &serde_json::Value,
) -> Result<&'static str, String> {
    let name = crate::engines::engine_name(engine.id());
    let text = |name: &str| {
        body.get(name)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
    };
    if engine.id() == "gemini"
        && (!matches!(
            text("permission_mode"),
            "" | "default" | "ask" | "manual" | "supervised"
        ) || matches!(legacy_kind(body), Some(ModeKind::Plans)))
    {
        return Err("Gemini CLI supports supervised mode only.".into());
    }
    let offered = modes::offered(engine);
    let wanted = modes::chosen(&offered, text("engine_mode"), legacy_kind(body)).map_err(|_| {
        if engine
            .modes()
            .iter()
            .any(|mode| mode.id == text("engine_mode").trim())
        {
            format!("{name} can't work without asking inside its folder here. Choose another mode.")
        } else {
            format!(
                "{name} has no mode called “{}”.",
                text("engine_mode").trim()
            )
        }
    })?;
    Ok(wanted.launch)
}

#[cfg(test)]
#[path = "engine_modes_tests.rs"]
mod tests;

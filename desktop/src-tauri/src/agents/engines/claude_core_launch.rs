use serde_json::Value;

use super::{
    extract_absolute_path, looks_like_permission_denial, record_background_tasks,
    record_task_update,
};

pub(crate) fn note_frame(value: &Value) {
    match value["type"].as_str() {
        Some("rate_limit_event") => crate::config::usage_limits::record_claude_rate_limit(value),
        Some("system") => match value["subtype"].as_str() {
            Some("init") => crate::engines::reported::claude_init("claude", value),
            Some("background_tasks_changed") => record_background_tasks(value),
            Some("task_updated") => record_task_update(value),
            _ => {}
        },
        _ => {}
    }
}

pub(crate) fn denial(text: &str) -> Option<Option<String>> {
    looks_like_permission_denial(text).then(|| extract_absolute_path(text))
}

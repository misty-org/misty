use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BackgroundTask {
    pub id: String,
    pub kind: String,
    pub agent: Option<String>,
    pub description: String,
    pub status: String,
}

#[derive(Clone, Debug)]
pub(crate) struct ListedTasks {
    pub tasks: Vec<BackgroundTask>,
}

static BACKGROUND_TASKS: std::sync::LazyLock<Mutex<HashMap<String, ListedTasks>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn background_tasks_in(value: &Value) -> Vec<BackgroundTask> {
    let text = |item: &Value, key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    value
        .get("tasks")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(BackgroundTask {
                        id: text(item, "task_id")?,
                        kind: text(item, "task_type").unwrap_or_default(),
                        agent: text(item, "subagent_type"),
                        description: text(item, "description").unwrap_or_default(),
                        status: "running".into(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn record_background_tasks(value: &Value) {
    let Some(session) = value.get("session_id").and_then(Value::as_str) else {
        return;
    };
    let mut tasks = background_tasks_in(value);
    let Ok(mut map) = BACKGROUND_TASKS.lock() else {
        return;
    };
    if let Some(before) = map.get(session) {
        for task in &mut tasks {
            if let Some(known) = before.tasks.iter().find(|known| known.id == task.id) {
                task.status = known.status.clone();
            }
        }
    }
    if tasks.is_empty() {
        map.remove(session);
    } else {
        map.insert(session.to_string(), ListedTasks { tasks });
    }
}

pub(super) fn record_task_update(value: &Value) {
    let (Some(session), Some(id), Some(status)) = (
        value.get("session_id").and_then(Value::as_str),
        value.get("task_id").and_then(Value::as_str),
        value.pointer("/patch/status").and_then(Value::as_str),
    ) else {
        return;
    };
    if let Ok(mut map) = BACKGROUND_TASKS.lock() {
        if let Some(task) = map
            .get_mut(session)
            .and_then(|listed| listed.tasks.iter_mut().find(|task| task.id == id))
        {
            task.status = status.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    
    

}

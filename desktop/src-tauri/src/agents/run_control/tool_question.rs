use serde_json::{Map, Value};

const MASK: &str = "••••••";

const INTERNAL: &[&str] = &[
    "scopeId",
    "documentId",
    "__mistyTaskId",
    "includeSnapshot",
    "device",
];

fn secret_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["password", "passwd", "passcode"]
        .iter()
        .any(|word| name.contains(word))
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn masked(value: &Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| {
                    (
                        key.clone(),
                        if secret_name(key) {
                            Value::String(MASK.to_owned())
                        } else {
                            masked(value)
                        },
                    )
                })
                .collect::<Map<_, _>>(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(masked).collect()),
        other => other.clone(),
    }
}

pub(crate) fn shown_fields(input: &Value) -> Vec<String> {
    let Some(fields) = input.as_object() else {
        return Vec::new();
    };
    fields
        .iter()
        .filter(|(key, _)| !INTERNAL.contains(&key.as_str()))
        .map(|(key, value)| {
            let shown = if secret_name(key) {
                MASK.to_owned()
            } else {
                value_text(&masked(value))
            };
            format!("{key}: {}", shown.trim())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn every_field_is_shown_but_handles_and_passwords() {
        let call = json!({ "scopeId": "tab-1", "action": "replace", "args": { "text": "all of it", "password": "hunter2" } });
        let shown = shown_fields(&call).join("\n");
        assert!(shown.contains("action: replace") && shown.contains("all of it"));
        assert!(!shown.contains("tab-1") && !shown.contains("hunter2"));
    }
}

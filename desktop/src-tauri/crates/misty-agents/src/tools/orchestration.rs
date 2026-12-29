//! What each `orchestration` action takes. The app's own parser writes it down in `orchestration.json`, from
//! `desktop/src/features/agents/tools/orchestration/contract.ts`, and a test there keeps the two in step.

use std::sync::LazyLock;

use serde_json::Value;

static ACTIONS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("orchestration.json")).expect("the orchestration actions")
});

/// An action with whether it only `read`s, whether a `worker` may use it, and its `inputSchema`.
pub fn action(name: &str) -> Option<&'static Value> {
    ACTIONS.iter().find(|row| row["action"] == name)
}

/// Its input as an agent is told it. The name of the action isn't part of that, and the limits on the length and the
/// letters of a text are left out, as they are refused in words.
pub fn input_schema(name: &str) -> Option<Value> {
    let mut schema = action(name)?["inputSchema"].clone();
    let whole = schema.as_object_mut()?;
    whole.remove("$schema");
    whole.remove("description");
    if let Some(required) = whole.get_mut("required").and_then(Value::as_array_mut) {
        required.retain(|field| field != "action");
    }
    if let Some(fields) = whole.get_mut("properties").and_then(Value::as_object_mut) {
        fields.remove("action");
        fields.values_mut().for_each(without_text_limits);
    }
    Some(schema)
}

fn without_text_limits(field: &mut Value) {
    if let Some(field) = field.as_object_mut() {
        for limit in ["pattern", "minLength", "maxLength"] {
            field.remove(limit);
        }
        if let Some(items) = field.get_mut("items") {
            without_text_limits(items);
        }
        if let Some(options) = field.get_mut("anyOf").and_then(Value::as_array_mut) {
            options.iter_mut().for_each(without_text_limits);
        }
    }
}

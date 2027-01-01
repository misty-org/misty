//! Writes what an action gave as plain lines. An agent reads it back with every step, so nothing is said twice and
//! nothing empty is said at all.

use serde_json::{Map, Value};

const SHORT_LINE: usize = 400;

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(parts) => parts.is_empty(),
        _ => false,
    }
}

fn word(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if text.contains('\n') => None,
        Value::String(text) => Some(text.clone()),
        Value::Bool(_) | Value::Number(_) => Some(value.to_string()),
        _ => None,
    }
}

/// An item of a list in one line, when everything in it is short.
fn one_line(parts: &Map<String, Value>) -> Option<String> {
    let mut line = Vec::new();
    for (name, value) in parts.iter().filter(|(_, value)| !is_empty(value)) {
        line.push(format!("{name}: {}", word(value)?));
    }
    let line = line.join(" | ");
    (line.chars().count() <= SHORT_LINE).then_some(line)
}

fn write(name: &str, value: &Value, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    if is_empty(value) {
        return;
    }
    if let Some(word) = word(value) {
        out.push_str(&format!("{pad}{name}: {word}\n"));
        return;
    }
    match value {
        Value::String(text) => {
            out.push_str(&format!(
                "{pad}{name}:\n\"\"\"\n{}\n\"\"\"\n",
                text.trim_end()
            ));
        }
        Value::Array(items) => {
            let words: Option<Vec<String>> = items.iter().map(word).collect();
            if let Some(words) = words {
                let line = words.join(", ");
                if line.chars().count() <= SHORT_LINE && !words.iter().any(|one| one.contains(", "))
                {
                    out.push_str(&format!("{pad}{name}: {line}\n"));
                    return;
                }
            }
            out.push_str(&format!("{pad}{name} ({}):\n", items.len()));
            for item in items {
                match item {
                    Value::Object(parts) => match one_line(parts) {
                        Some(line) => out.push_str(&format!("{pad}- {line}\n")),
                        None => {
                            out.push_str(&format!("{pad}-\n"));
                            for (name, value) in parts {
                                write(name, value, depth + 1, out);
                            }
                        }
                    },
                    item => match word(item) {
                        Some(word) => out.push_str(&format!("{pad}- {word}\n")),
                        None => out.push_str(&format!("{pad}- {item}\n")),
                    },
                }
            }
        }
        Value::Object(parts) => {
            out.push_str(&format!("{pad}{name}:\n"));
            for (name, value) in parts {
                write(name, value, depth + 1, out);
            }
        }
        _ => {}
    }
}

pub(super) fn plain(value: &Value) -> String {
    let mut out = String::new();
    match value {
        Value::Object(parts) => {
            for (name, value) in parts {
                write(name, value, 0, &mut out);
            }
        }
        value => write("result", value, 0, &mut out),
    }
    if out.is_empty() {
        out.push_str(match value {
            Value::Object(parts) if parts.values().any(Value::is_array) => "Nothing found.\n",
            _ => "Done.\n",
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn says_what_is_there_and_nothing_else() {
        assert_eq!(
            plain(&json!({
                "title": "Home", "note": null, "tags": [],
                "tasks": [{ "id": "t1", "title": "One", "due": "" }, { "id": "t2", "title": "Two" }],
                "text": "a\nb\n",
            })),
            "tasks (2):\n- id: t1 | title: One\n- id: t2 | title: Two\ntext:\n\"\"\"\na\nb\n\"\"\"\ntitle: Home\n"
        );
        assert_eq!(plain(&json!({ "tasks": [] })), "Nothing found.\n");
        assert_eq!(plain(&json!({})), "Done.\n");
    }
}

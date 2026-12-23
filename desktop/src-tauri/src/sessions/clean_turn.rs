//! What leaves this computer of a conversation: no known secrets, no paths outside the workspace, and only the
//! start and end of long output.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Map, Value};

/// The server refuses a turn larger than 512 KiB.
const MAX_BYTES: usize = 480 * 1024;
const OUTPUT_CHARS: usize = 4_000;
const TEXT_CHARS: usize = 64_000;

static PATHS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(^|[^\w.~-])(?:~/|/(?:Users|home|root|private|var|tmp|opt|Volumes|mnt|media|etc)/|[A-Za-z]:\\)[^\s"'`<>()\[\]{},;|]*"#,
    )
    .expect("the path pattern is valid")
});

fn clean_text(text: &str, folder: &str) -> String {
    let mut text = text.replace('\0', "");
    if folder.len() > 1 {
        let mut inside = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(at) = rest.find(folder) {
            let after = &rest[at + folder.len()..];
            let whole = after
                .chars()
                .next()
                .is_none_or(|next| !next.is_alphanumeric() && !matches!(next, '-' | '_' | '.'));
            inside.push_str(&rest[..at]);
            inside.push_str(if whole { "." } else { folder });
            rest = after;
        }
        inside.push_str(rest);
        text = inside;
    }
    let text = PATHS.replace_all(&text, |found: &Captures| format!("{}[path]", &found[1]));
    engine::redact::redact_secrets(&text)
}

fn shorten(text: String, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text;
    }
    let (start, end) = (limit / 4, limit - limit / 4);
    let head: String = text.chars().take(start).collect();
    let tail: String = text.chars().skip(count - end).collect();
    format!("{head}\n… {} characters left out …\n{tail}", count - limit)
}

fn clean(value: Value, folder: &str, output: bool, scale: usize) -> Value {
    match value {
        Value::String(text) => {
            let limit = if output { OUTPUT_CHARS } else { TEXT_CHARS };
            Value::String(shorten(clean_text(&text, folder), limit / scale))
        }
        Value::Array(items) => items
            .into_iter()
            .map(|item| clean(item, folder, output, scale))
            .collect(),
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(name, item)| {
                    let output = output || matches!(name.as_str(), "result" | "error" | "output");
                    (
                        clean_text(&name, folder),
                        clean(item, folder, output, scale),
                    )
                })
                .collect::<Map<_, _>>(),
        ),
        other => other,
    }
}

/// The copy of a saved turn that other devices may read. `folder` is the workspace's own folder.
pub fn clean_turn(document: &str, folder: &str) -> Option<String> {
    let folder = folder.trim_end_matches(['/', '\\']);
    let turn: Value = serde_json::from_str(document).ok()?;
    for scale in [1, 4, 16, 64] {
        let text = clean(turn.clone(), folder, false, scale).to_string();
        if text.len() <= MAX_BYTES {
            return Some(text);
        }
    }
    // Thousands of steps: keep what was said and leave the steps' details out.
    let mut turn = clean(turn, folder, false, 16);
    for event in turn["events"].as_array_mut()? {
        if let Some(payload) = event["payload"].as_object_mut() {
            payload.remove("arguments");
            payload.remove("result");
            if let Some(item) = payload.get_mut("item").and_then(Value::as_object_mut) {
                for name in ["input", "output", "diff", "changes", "results", "html"] {
                    if let Some(detail) = item.get_mut(name) {
                        *detail = if detail.is_array() {
                            Value::Array(Vec::new())
                        } else {
                            Value::Null
                        };
                    }
                }
            }
        }
    }
    let text = turn.to_string();
    (text.len() <= MAX_BYTES).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cleaned(turn: Value) -> Value {
        serde_json::from_str(&clean_turn(&turn.to_string(), "/Users/sam/My App/").unwrap()).unwrap()
    }

    #[test]
    fn paths_in_the_workspace_stay_and_the_rest_go() {
        let turn = cleaned(json!({
            "run": { "prompt": "Compare /Users/sam/My App/src/a.ts with ~/notes.md and C:\\Users\\sam\\b.txt" },
            "events": [{ "payload": { "arguments": {
                "cwd": "/Users/sam/My App",
                "other": "/Users/sam/My Application/x",
                "log": "wrote (/private/tmp/out.log) and/or https://example.com/home/page",
                "env": "PATH=/usr/bin:/Users/sam/bin file:///Users/sam/x ./tmp/y",
            } } }],
        }));
        assert_eq!(
            turn["run"]["prompt"],
            "Compare ./src/a.ts with [path] and [path]"
        );
        let arguments = &turn["events"][0]["payload"]["arguments"];
        assert_eq!(arguments["cwd"], ".");
        assert_eq!(arguments["other"], "[path] Application/x");
        assert_eq!(
            arguments["log"],
            "wrote ([path]) and/or https://example.com/home/page"
        );
        assert_eq!(
            arguments["env"],
            "PATH=/usr/bin:[path] file://[path] ./tmp/y"
        );
    }

    #[test]
    fn known_secrets_go_and_ordinary_words_stay() {
        let token = ["gh", "p_abcdefghijklmnopqrstuvwxyz0123456789"].concat();
        let turn = cleaned(json!({ "events": [{ "payload": {
            "result": format!("ANTHROPIC_API_KEY=sk-ant-abc123 {token}"),
            "text": "Split task-list into risk-free steps",
        } }] }));
        let payload = &turn["events"][0]["payload"];
        assert!(!payload["result"].as_str().unwrap().contains("abc"));
        assert_eq!(payload["text"], "Split task-list into risk-free steps");
    }

    #[test]
    fn long_output_keeps_its_start_and_end() {
        let output = format!("start{}end", "x".repeat(50_000));
        let turn = cleaned(
            json!({ "events": [{ "payload": { "result": output.clone(), "text": output.clone() } }] }),
        );
        let payload = &turn["events"][0]["payload"];
        let result = payload["result"].as_str().unwrap();
        assert!(result.starts_with("start") && result.ends_with("end") && result.len() < 5_000);
        assert_eq!(payload["text"], output);
    }

    #[test]
    fn a_huge_turn_still_fits() {
        let step = json!({ "payload": { "result": "é".repeat(4_000), "arguments": { "a": "b".repeat(4_000) } } });
        let item = json!({ "payload": { "item": { "id": "i", "type": "file_change", "diff": "d".repeat(4_000),
            "changes": [{ "path": "a.ts", "diff": "d".repeat(4_000) }] } } });
        let mut events = vec![step; 3_000];
        events.extend(vec![item; 1_000]);
        let turn = json!({ "run": { "prompt": "go" }, "events": events });
        let text = clean_turn(&turn.to_string(), "/w").unwrap();
        assert!(text.len() <= MAX_BYTES);
        assert!(text.contains("\"prompt\":\"go\""));
        assert!(text.contains("\"changes\":[]"));
    }

    #[test]
    fn what_is_not_a_turn_is_not_sent() {
        assert_eq!(clean_turn("not json", "/w"), None);
    }
}

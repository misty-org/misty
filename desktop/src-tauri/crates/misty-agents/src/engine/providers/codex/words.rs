//! Codex's items, requests and hooks in the words and shapes a step shows.

use serde_json::{json, Value};

use crate::engine::items::{Question, QuestionOption};

use super::protocol as wire;

const MOST_LINES: usize = 20;

fn patch_name(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches('/').to_owned()
}

/// Codex gives the whole text of a file it adds or deletes. This makes a patch of it.
pub(super) fn whole_file_patch(path: &str, text: &str, added: bool) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let name = patch_name(path);
    let body = text.strip_suffix('\n').unwrap_or(text);
    let lines: Vec<&str> = body.split('\n').collect();
    let count = lines.len();
    let (sign, mut out) = if added {
        (
            '+',
            format!(
                "diff --git a/{name} b/{name}\n--- /dev/null\n+++ b/{name}\n@@ -0,0 +1,{count} @@"
            ),
        )
    } else {
        (
            '-',
            format!(
                "diff --git a/{name} b/{name}\n--- a/{name}\n+++ /dev/null\n@@ -1,{count} +0,0 @@"
            ),
        )
    };
    for line in lines {
        out.push('\n');
        out.push(sign);
        out.push_str(line);
    }
    if !text.ends_with('\n') {
        out.push_str("\n\\ No newline at end of file");
    }
    Some(out)
}

/// One file's patch as it stands in a patch of several files.
pub(super) fn in_whole_patch(path: &str, move_to: Option<&str>, diff: &str) -> String {
    let diff = diff.strip_suffix('\n').unwrap_or(diff);
    if !diff.starts_with("@@") {
        return diff.to_owned();
    }
    let from = patch_name(path);
    let to = move_to.map(patch_name).unwrap_or_else(|| from.clone());
    format!("diff --git a/{from} b/{to}\n--- a/{from}\n+++ b/{to}\n{diff}")
}

fn texts(parts: &[Value]) -> String {
    parts
        .iter()
        .filter_map(|part| {
            part["text"]
                .as_str()
                .or_else(|| part.pointer("/resource/text").and_then(Value::as_str))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The page an MCP tool wants shown with its answer.
fn app_of(result: &wire::McpToolCallResult, told: Option<String>) -> Option<String> {
    told.or_else(|| {
        let meta = result.meta.as_ref()?;
        meta.pointer("/ui/resourceUri")
            .or_else(|| meta.get("ui/resourceUri"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    })
    .filter(|uri| !uri.trim().is_empty())
}

fn holds_app(parts: &[Value]) -> bool {
    parts.iter().any(|part| {
        part.pointer("/resource/uri")
            .or_else(|| part.get("uri"))
            .and_then(Value::as_str)
            .is_some_and(|uri| uri.starts_with("ui://"))
    })
}

/// An MCP tool's answer: its words, or all of it when it has a page to show, which needs the rest.
pub(super) fn mcp_answer(
    result: Option<wire::McpToolCallResult>,
    error: Option<wire::McpToolCallError>,
    failed: bool,
    app: Option<String>,
) -> Option<Value> {
    if let Some(error) = error {
        return Some(json!({ "isError": true, "content": error.message }));
    }
    let result = result?;
    let app = app_of(&result, app);
    if app.is_some() || holds_app(&result.content) {
        let mut whole = serde_json::to_value(&result).ok()?;
        if let Some(uri) = app {
            if !whole["_meta"].is_object() {
                whole["_meta"] = json!({});
            }
            if !whole["_meta"]["ui"].is_object() {
                whole["_meta"]["ui"] = json!({});
            }
            whole["_meta"]["ui"]["resourceUri"] = json!(uri);
        }
        return Some(whole);
    }
    let mut said = texts(&result.content);
    if said.trim().is_empty() {
        if let Some(fields) = result
            .structured_content
            .as_ref()
            .filter(|fields| !fields.is_null())
        {
            said = serde_json::to_string_pretty(fields).unwrap_or_default();
        }
    }
    Some(answer(said, failed))
}

pub(super) fn dynamic_answer(parts: &[Value], failed: bool) -> Value {
    answer(texts(parts), failed)
}

fn answer(said: String, failed: bool) -> Value {
    if failed {
        json!({ "isError": true, "content": said })
    } else {
        json!({ "content": said })
    }
}

/// What a web search did, once each.
pub(super) fn searched(query: String, action: Option<wire::WebSearchAction>) -> Vec<String> {
    let mut said = Vec::new();
    match action {
        Some(wire::WebSearchAction::Search { queries, query }) => {
            said.extend(query);
            said.extend(queries.into_iter().flatten());
        }
        Some(wire::WebSearchAction::OpenPage { url }) => said.extend(url),
        Some(wire::WebSearchAction::FindInPage { pattern, url }) => {
            said.push(match (pattern, url) {
                (Some(pattern), Some(url)) => format!("{pattern} in {url}"),
                (pattern, url) => pattern.or(url).unwrap_or_default(),
            });
        }
        _ => {}
    }
    if said.iter().all(|one| one.trim().is_empty()) {
        said = vec![query];
    }
    let mut once: Vec<String> = Vec::new();
    for one in said {
        let one = one.trim();
        if !one.is_empty() && !once.iter().any(|kept| kept == one) {
            once.push(one.to_owned());
        }
    }
    once
}

/// The headline of a request, with what exactly is asked under it.
pub(super) fn with_details(headline: String, details: Vec<String>) -> String {
    let more = details.len().saturating_sub(MOST_LINES);
    let mut lines = vec![headline];
    lines.extend(details.into_iter().take(MOST_LINES));
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
    lines.join("\n")
}

fn place(path: &wire::FileSystemPath) -> String {
    use wire::FileSystemSpecialPath as Special;
    match path {
        wire::FileSystemPath::Path { path } => path.clone(),
        wire::FileSystemPath::GlobPattern { pattern } => pattern.clone(),
        wire::FileSystemPath::Special { value } => match value {
            Special::Root => "everything on this computer".to_owned(),
            Special::Minimal => "the system files programs need".to_owned(),
            Special::ProjectRoots { subpath } => match subpath {
                Some(subpath) => format!("{subpath} in the project"),
                None => "the project's folders".to_owned(),
            },
            Special::Tmpdir | Special::SlashTmp => "the temporary folder".to_owned(),
            Special::Unknown { path, subpath } => match subpath {
                Some(subpath) => format!("{path}/{subpath}"),
                None => path.clone(),
            },
            Special::Unrecognized => "a place Misty doesn't know".to_owned(),
        },
        wire::FileSystemPath::Unknown => "a place Misty doesn't know".to_owned(),
    }
}

/// The files and network a request wants opened, a line each.
pub(super) fn access_lines(
    files: Option<&wire::AdditionalFileSystemPermissions>,
    network: Option<&wire::AdditionalNetworkPermissions>,
) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(files) = files {
        for path in files.write.iter().flatten() {
            lines.push(format!("Change {path}"));
        }
        for path in files.read.iter().flatten() {
            lines.push(format!("Read {path}"));
        }
        for entry in files.entries.iter().flatten() {
            let place = place(&entry.path);
            lines.push(match entry.access {
                wire::FileSystemAccessMode::Read => format!("Read {place}"),
                wire::FileSystemAccessMode::Write => format!("Change {place}"),
                wire::FileSystemAccessMode::Deny => format!("No access to {place}"),
                wire::FileSystemAccessMode::Unknown => format!("Open {place}"),
            });
        }
    }
    if network.is_some_and(|network| network.enabled == Some(true)) {
        lines.push("Use the network".to_owned());
    }
    let mut once: Vec<String> = Vec::new();
    for line in lines {
        if !once.contains(&line) {
            once.push(line);
        }
    }
    once
}

/// Every file a change touches, unless the headline already says all of it.
pub(super) fn change_lines(changes: &[Value]) -> Vec<String> {
    if changes.len() == 1 && changes[0]["kind"].as_str() == Some("update") {
        return Vec::new();
    }
    changes
        .iter()
        .filter_map(|change| {
            let path = change["path"].as_str()?;
            Some(match (change["kind"].as_str(), change["moveTo"].as_str()) {
                (Some("add"), _) => format!("Add {path}"),
                (Some("delete"), _) => format!("Delete {path}"),
                (_, Some(to)) => format!("Move {path} to {to}"),
                _ => format!("Change {path}"),
            })
        })
        .collect()
}

pub(super) fn command_details(params: &wire::CommandExecutionRequestApprovalParams) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(cwd) = params.cwd.as_deref().filter(|cwd| !cwd.trim().is_empty()) {
        lines.push(format!("In {cwd}"));
    }
    if let Some(network) = params.network_approval_context.as_ref() {
        let how = match network.protocol {
            wire::NetworkApprovalProtocol::Http => " over HTTP",
            wire::NetworkApprovalProtocol::Https => " over HTTPS",
            wire::NetworkApprovalProtocol::Socks5Tcp => " over SOCKS5 (TCP)",
            wire::NetworkApprovalProtocol::Socks5Udp => " over SOCKS5 (UDP)",
            wire::NetworkApprovalProtocol::Unknown => "",
        };
        lines.push(format!("Connect to {}{how}", network.host));
    }
    if let Some(more) = params.additional_permissions.as_ref() {
        lines.extend(access_lines(
            more.file_system.as_ref(),
            more.network.as_ref(),
        ));
    }
    lines
}

/// The words of a warning, whichever of Codex's shapes it came in.
pub(super) fn warning(params: &Value) -> Option<String> {
    let text = |key: &str| {
        params[key]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    if let Some(message) = text("message") {
        return Some(message.to_owned());
    }
    let summary = text("summary")?;
    Some(match text("details") {
        Some(details) => format!("{summary}\n{details}"),
        None => summary.to_owned(),
    })
}

/// Text a program wrote for a terminal, without its colors and cursor moves.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if !c.is_control() || matches!(c, '\n' | '\t') {
                out.push(c);
            }
            continue;
        }
        match chars.next() {
            Some('[') => {
                for c in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        chars.next_if_eq(&'\\');
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// What a hook had to say: its warnings, and why it stopped the turn.
pub(super) fn hook_words(run: &Value) -> Vec<String> {
    let said = |kind: &str| {
        run["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|entry| entry["kind"].as_str() == Some(kind))
            .filter_map(|entry| entry["text"].as_str())
            .map(|text| plain(text).trim().to_owned())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let event = run["eventName"].as_str().unwrap_or("A");
    let label = match run["source"].as_str() {
        Some(source) => format!("{event} hook ({source})"),
        None => format!("{event} hook"),
    };
    let mut out = Vec::new();
    let warning = said("warning");
    if !warning.is_empty() {
        out.push(format!("{label}: {warning}"));
    }
    if run["status"].as_str() == Some("stopped") {
        let reason = said("stop");
        if !reason.is_empty() {
            out.push(format!("{label} stopped the turn: {reason}"));
        }
    }
    out
}

/// A question Codex asks without waiting for the answer.
pub(super) fn open_questions(questions: &[wire::AsyncUserInputQuestion]) -> Vec<Question> {
    questions
        .iter()
        .enumerate()
        .filter(|(_, question)| !question.title.trim().is_empty())
        .map(|(index, question)| Question {
            id: format!("q{}", index + 1),
            header: None,
            question: question.title.trim().to_owned(),
            options: question
                .options
                .iter()
                .flatten()
                .map(|label| QuestionOption {
                    id: None,
                    label: label.clone(),
                    description: None,
                    preview: None,
                })
                .collect(),
            multiple: false,
            free_text: true,
        })
        .collect()
}

/// The person's answers as a message, or None when there is none.
pub(super) fn answered(questions: &[Question], answers: &Value) -> Option<String> {
    let given: Vec<(&str, String)> = questions
        .iter()
        .filter_map(|question| {
            let given = answers
                .get(question.question.as_str())
                .or_else(|| answers.get(question.id.as_str()))?;
            let text = match given {
                Value::String(text) => text.trim().to_owned(),
                Value::Array(all) => all
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => String::new(),
            };
            (!text.is_empty()).then_some((question.question.as_str(), text))
        })
        .collect();
    if given.is_empty() {
        return None;
    }
    Some(
        given
            .iter()
            .map(|(question, text)| format!("{question}\n{text}"))
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}

/// Questions nobody answered in time, as text that stays in the chat.
pub(super) fn left_open(questions: &[Question]) -> String {
    questions
        .iter()
        .map(|question| {
            let mut lines = vec![question.question.clone()];
            lines.extend(
                question
                    .options
                    .iter()
                    .map(|option| format!("- {}", option.label)),
            );
            lines.join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_file_becomes_a_patch() {
        assert_eq!(
            whole_file_patch("/w/a.txt", "one\ntwo\n", true).unwrap(),
            "diff --git a/w/a.txt b/w/a.txt\n--- /dev/null\n+++ b/w/a.txt\n@@ -0,0 +1,2 @@\n+one\n+two"
        );
        assert_eq!(
            whole_file_patch("a", "one", false).unwrap(),
            "diff --git a/a b/a\n--- a/a\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-one\n\\ No newline at end of file"
        );
        assert_eq!(whole_file_patch("a", "", true), None);
    }

    #[test]
    fn an_mcp_answer_is_words_unless_it_has_a_page() {
        let result = |value: Value| serde_json::from_value::<wire::McpToolCallResult>(value).ok();
        let said = json!({ "content": [{ "type": "text", "text": "hi" }], "structuredContent": { "a": 1 } });
        assert_eq!(
            mcp_answer(result(said.clone()), None, false, None),
            Some(json!({ "content": "hi" }))
        );
        assert_eq!(
            mcp_answer(
                None,
                Some(wire::McpToolCallError {
                    message: "no".into()
                }),
                true,
                None
            ),
            Some(json!({ "isError": true, "content": "no" }))
        );
        let whole = mcp_answer(result(said), None, false, Some("ui://x".into())).unwrap();
        assert_eq!(whole["_meta"]["ui"]["resourceUri"], "ui://x");
        assert!(whole["content"].is_array());
    }

    #[test]
    fn a_search_says_each_thing_once() {
        assert_eq!(
            searched(
                "a".into(),
                Some(wire::WebSearchAction::Search {
                    query: Some("a".into()),
                    queries: Some(vec!["b".into(), "a".into()]),
                })
            ),
            ["a", "b"]
        );
        assert_eq!(
            searched(
                "".into(),
                Some(wire::WebSearchAction::FindInPage {
                    pattern: Some("x".into()),
                    url: Some("https://a.b".into()),
                })
            ),
            ["x in https://a.b"]
        );
        assert_eq!(searched("q".into(), None), ["q"]);
    }

    #[test]
    fn a_hook_speaks_without_terminal_colors() {
        let run = json!({
            "eventName": "stop", "source": "user", "status": "stopped",
            "entries": [
                { "kind": "warning", "text": "\u{1b}[31mcareful\u{1b}[0m" },
                { "kind": "feedback", "text": "quiet" },
                { "kind": "stop", "text": "done here" },
            ],
        });
        assert_eq!(
            hook_words(&run),
            [
                "stop hook (user): careful",
                "stop hook (user) stopped the turn: done here"
            ]
        );
    }

    #[test]
    fn a_warning_is_read_from_either_shape() {
        assert_eq!(
            warning(&json!({ "summary": "Bad key", "details": "line 3" })).as_deref(),
            Some("Bad key\nline 3")
        );
        assert_eq!(warning(&json!({ "message": "m" })).as_deref(), Some("m"));
        assert_eq!(warning(&json!({})), None);
    }
}

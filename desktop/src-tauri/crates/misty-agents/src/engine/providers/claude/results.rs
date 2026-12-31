//! What a tool of Claude's gave back: words for its row, the files it changed and the pages it found.

use serde_json::{json, Value};

use crate::engine::items::{
    FileChangeDetail, FileChangeKind, ItemBody, ItemStatus, SearchKind, SearchResult,
};
use crate::engine::redact::clip;

/// A part of a result nobody knows is shown as it came, up to here.
const UNKNOWN_PART_CAP: usize = 4_000;

/// What Claude Code says about a result beside its text. Only the first name is on its output, the other one is in its
/// saved sessions.
pub(crate) fn noted(frame: &Value) -> Option<&Value> {
    ["tool_use_result", "toolUseResult"]
        .into_iter()
        .find_map(|key| frame.get(key).filter(|value| !value.is_null()))
}

fn field(value: &Value, key: &str) -> Option<String> {
    value[key]
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

fn part_text(part: &Value) -> Option<String> {
    if let Some(text) = part.as_str() {
        return Some(text.to_owned());
    }
    match part["type"].as_str().unwrap_or("") {
        "text" => part["text"].as_str().map(str::to_owned),
        "image" => Some("[Image]".to_owned()),
        "audio" => Some("[Audio]".to_owned()),
        "document" => Some(match field(part, "title") {
            Some(title) => format!("[Document: {title}]"),
            None => "[Document]".to_owned(),
        }),
        "tool_reference" => field(part, "tool_name"),
        "resource_link" => match (field(part, "name"), field(part, "uri")) {
            (Some(name), Some(uri)) => Some(format!("{name}: {uri}")),
            (name, uri) => name.or(uri),
        },
        "resource" => field(&part["resource"], "text").or_else(|| field(&part["resource"], "uri")),
        // Whatever it holds could be a whole file.
        kind if ["source", "data", "blob"]
            .iter()
            .any(|key| part.get(*key).is_some()) =>
        {
            Some(format!("[{kind}]"))
        }
        _ => Some(clip(&part.to_string(), UNKNOWN_PART_CAP)),
    }
}

/// The words of a result. A picture or a file in it is only named.
pub(super) fn text_of(block: &Value) -> String {
    match block.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(part_text)
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Whether a part of a message calls a tool. Anthropic runs some of them itself.
pub(super) fn is_call(kind: Option<&str>) -> bool {
    matches!(kind, Some("tool_use" | "server_tool_use" | "mcp_tool_use"))
}

/// The name of the tool a part calls.
pub(super) fn called(block: &Value) -> String {
    let name = block["name"].as_str().unwrap_or("tool");
    match field(block, "server_name") {
        Some(server) => format!("mcp__{server}__{name}"),
        None => name.to_owned(),
    }
}

fn ran_elsewhere(content: &Value) -> String {
    let words = |key: &str| field(content, key);
    if let Some(code) = words("error_code") {
        return match words("error_message") {
            Some(why) => format!("{code}: {why}"),
            None => code,
        };
    }
    let printed: Vec<String> = ["stdout", "stderr"].into_iter().filter_map(words).collect();
    if !printed.is_empty() {
        return printed.join("\n");
    }
    if let Some(found) = content["tool_references"].as_array() {
        let names: Vec<String> = found.iter().filter_map(part_text).collect();
        return names.join("\n");
    }
    words("text")
        .or_else(|| words("content"))
        .or_else(|| words("url"))
        .unwrap_or_else(|| match content.get("return_code") {
            Some(_) => String::new(),
            None => clip(&content.to_string(), UNKNOWN_PART_CAP),
        })
}

/// The result in this part, if it is one, and what is noted beside it. One of a tool that ran at Anthropic is made to
/// look like any other.
pub(super) fn result_in(block: &Value) -> Option<(Value, Option<Value>)> {
    let kind = block["type"].as_str()?;
    if kind == "tool_result" {
        return Some((block.clone(), None));
    }
    if !kind.ends_with("_tool_result") {
        return None;
    }
    let content = &block["content"];
    let failed = block["is_error"].as_bool() == Some(true)
        || content["type"]
            .as_str()
            .is_some_and(|kind| kind.ends_with("_tool_result_error"));
    let pages = content
        .as_array()
        .filter(|_| kind == "web_search_tool_result");
    let shown = match pages {
        Some(pages) => Value::from(
            pages
                .iter()
                .filter_map(|page| {
                    Some(format!(
                        "{}: {}",
                        field(page, "title")?,
                        field(page, "url")?
                    ))
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        None if content.is_object() => Value::from(ran_elsewhere(content)),
        None => content.clone(),
    };
    let result = json!({
        "type": "tool_result",
        "tool_use_id": block["tool_use_id"].as_str()?,
        "is_error": failed,
        "content": shown,
    });
    let beside = pages.map(|pages| json!({ "results": [{ "content": pages }] }));
    Some((result, beside))
}

/// How a call that never ran, or was cut short, ended.
pub(super) fn cut_short(frame: &Value, native: &str, stopping: bool) -> Option<ItemStatus> {
    let kind = frame["tool_result_meta"]
        .as_array()?
        .iter()
        .find(|meta| meta["id"].as_str() == Some(native))?["non_execution_kind"]
        .as_str()?;
    match kind {
        "interrupted" => Some(ItemStatus::Interrupted),
        "cancelled" => Some(ItemStatus::Cancelled),
        "user-rejected" if stopping => Some(ItemStatus::Interrupted),
        "user-rejected" => Some(ItemStatus::Cancelled),
        _ => None,
    }
}

fn without_tools_note(text: &str) -> &str {
    text.trim_start()
        .strip_prefix("<tools-used-before-summary>")
        .and_then(|rest| rest.split_once("</tools-used-before-summary>"))
        .filter(|(names, _)| !names.contains('<'))
        .map_or(text, |(_, after)| after.trim_start())
}

fn without_usage(text: &str) -> &str {
    text.trim_end()
        .strip_suffix("</usage>")
        .and_then(|head| head.rsplit_once("<usage>"))
        .filter(|(before, inside)| {
            !inside.contains('<') && (before.is_empty() || before.ends_with('\n'))
        })
        .map_or(text, |(before, _)| before)
}

fn without_agent_id(text: &str) -> &str {
    let whole = text.trim_end();
    let (before, last) = whole.rsplit_once('\n').unwrap_or(("", whole));
    let note = last.ends_with(')')
        && last
            .strip_prefix("agentId: ")
            .and_then(|rest| rest.split_once(" (use SendMessage with to: '"))
            .and_then(|(id, rest)| rest.strip_prefix(id))
            .is_some_and(|rest| rest.starts_with('\''));
    if note {
        before
    } else {
        text
    }
}

/// A helper's own words, without the notes Claude Code puts around them for the main agent.
pub(super) fn report_of(text: &str) -> String {
    let text = without_agent_id(without_usage(without_tools_note(text)));
    let framed = text.split_once('\n').filter(|(first, _)| {
        first.starts_with("[Subagent hand-back] ") && first.ends_with(" The report follows:")
    });
    let report = match framed {
        Some((_, report)) => report
            .lines()
            .map(|line| line.strip_prefix("  ").unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n"),
        None => text.to_owned(),
    };
    report.trim().to_owned()
}

/// Whether the result only says that the helper has started.
pub(super) fn only_launched(noted: Option<&Value>, text: &str) -> bool {
    noted.is_some_and(|noted| {
        noted["isAsync"].as_bool() == Some(true)
            || noted["status"].as_str() == Some("async_launched")
    }) || without_tools_note(text)
        .trim_start()
        .starts_with("Async agent launched successfully")
}

/// Whether the result only says that the command goes on in the background, and as what, if it says so.
pub(super) fn left_running(noted: Option<&Value>, text: &str) -> Option<Option<String>> {
    if let Some(task) = noted.and_then(|noted| field(noted, "backgroundTaskId")) {
        return Some(Some(task));
    }
    let first = text.trim_start().lines().next().unwrap_or("");
    let says = first.starts_with("Command running in background with ID: ")
        || (first.starts_with("Command was ")
            && first.contains(" backgrounded")
            && first.contains(" with ID: "));
    says.then(|| {
        let (_, rest) = first.split_once(" with ID: ")?;
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        Some(id).filter(|id| !id.is_empty())
    })
}

/// The number in "(exit code 1)".
pub(super) fn exit_code_in(summary: &str) -> Option<i32> {
    let (_, rest) = summary.rsplit_once("exit code ")?;
    let digits: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    digits.parse().ok()
}

fn hunk_text(hunk: &Value) -> Option<String> {
    let number = |key: &str| hunk[key].as_u64().unwrap_or(0);
    let mut text = format!(
        "@@ -{},{} +{},{} @@",
        number("oldStart"),
        number("oldLines"),
        number("newStart"),
        number("newLines")
    );
    for line in hunk["lines"].as_array()?.iter().filter_map(Value::as_str) {
        text.push('\n');
        text.push_str(line);
    }
    Some(text)
}

fn whole_file(content: &str) -> String {
    let ended = content.ends_with('\n');
    let lines: Vec<&str> = content
        .strip_suffix('\n')
        .unwrap_or(content)
        .split('\n')
        .collect();
    let mut text = format!("@@ -0,0 +1,{} @@", lines.len());
    for line in lines {
        text.push_str("\n+");
        text.push_str(line);
    }
    if !ended {
        text.push_str("\n\\ No newline at end of file");
    }
    text
}

/// The change an edit made, when Claude Code says which lines.
fn file_change(input: &Value, noted: &Value) -> Option<ItemBody> {
    let path = field(noted, "filePath").or_else(|| field(input, "file_path"))?;
    let hunks = noted["structuredPatch"].as_array()?;
    let made = noted["type"].as_str() == Some("create");
    let diff = if !hunks.is_empty() {
        hunks
            .iter()
            .filter_map(hunk_text)
            .collect::<Vec<_>>()
            .join("\n")
    } else if made {
        noted["content"]
            .as_str()
            .filter(|content| !content.is_empty())
            .map(whole_file)
            .unwrap_or_default()
    } else {
        return None;
    };
    let count = |sign: char| {
        let lines = diff.lines().filter(|line| line.starts_with(sign)).count();
        Some(u32::try_from(lines).unwrap_or(u32::MAX))
    };
    let (additions, deletions) = (count('+'), count('-'));
    let diff = Some(diff).filter(|diff| !diff.is_empty());
    Some(ItemBody::FileChange {
        path: path.clone(),
        changes: vec![FileChangeDetail {
            path,
            kind: if made {
                FileChangeKind::Add
            } else {
                FileChangeKind::Update
            },
            move_to: None,
            diff: diff.clone(),
        }],
        additions,
        deletions,
        diff,
    })
}

fn web_search(input: &Value, noted: &Value) -> Option<ItemBody> {
    let results: Vec<SearchResult> = noted["results"]
        .as_array()?
        .iter()
        .flat_map(|result| result["content"].as_array().into_iter().flatten())
        .filter_map(|page| {
            Some(SearchResult {
                title: field(page, "title"),
                location: field(page, "url")?,
                snippet: None,
            })
        })
        .collect();
    if results.is_empty() {
        return None;
    }
    Some(ItemBody::Search {
        kind: SearchKind::Web,
        queries: field(noted, "query")
            .or_else(|| field(input, "query"))
            .into_iter()
            .collect(),
        results,
    })
}

/// What a finished call shows better than its input and text would.
pub(super) fn richer(tool: &str, input: &Value, noted: &Value) -> Option<ItemBody> {
    match tool {
        "Edit" | "MultiEdit" | "Write" => file_change(input, noted),
        "WebSearch" | "web_search" => web_search(input, noted),
        _ => None,
    }
}

#[cfg(test)]
#[path = "results_tests.rs"]
mod tests;

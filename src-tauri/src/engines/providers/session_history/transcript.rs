//! Text-only projection of T3 AgentSessionScanner.ts. Skip hidden Claude
//! records, prefer Codex response items and retain only Pi's active branch.
use super::super::ImportedSessionMessage as Message;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
};

fn message(role: &str, content: &Value) -> Option<Message> {
    if !matches!(role, "user" | "assistant") {
        return None;
    }
    let text = if let Some(s) = content.as_str() {
        s.trim().to_owned()
    } else {
        content
            .as_array()?
            .iter()
            .filter(|b| {
                matches!(
                    b["type"].as_str(),
                    Some("input_text" | "output_text" | "text")
                )
            })
            .filter_map(|b| b["text"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    };
    (!text.is_empty()).then(|| Message {
        role: role.into(),
        text,
    })
}

fn project(engine: &str, r: &Value) -> Option<Message> {
    match engine {
        "claude" => {
            if ["isSidechain", "isMeta", "isCompactSummary"]
                .into_iter()
                .any(|flag| r[flag] == true)
                || r["message"]["model"] == "<synthetic>"
            {
                return None;
            }
            let role = r["type"].as_str()?;
            if r["message"]["role"].as_str().is_some_and(|s| s != role) {
                return None;
            }
            message(role, &r["message"]["content"])
        }
        "codex" if r["type"] == "response_item" && r["payload"]["type"] == "message" => {
            let data = &r["payload"];
            message(data["role"].as_str()?, &data["content"])
        }
        "codex" if r["type"] == "event_msg" => {
            let data = &r["payload"];
            match data["type"].as_str()? {
                "user_message" => message("user", &data["message"]),
                "agent_message" => message("assistant", &data["message"]),
                _ => None,
            }
        }
        "pi" if r["type"] == "message" => {
            message(r["message"]["role"].as_str()?, &r["message"]["content"])
        }
        _ => None,
    }
}

#[derive(Default)]
struct Entry {
    parent: Option<String>,
    value: Option<Message>,
}

// A Pi transcript can contain abandoned branches. Even non-message records
// can be parents, or the current leaf.
fn branch(mut tree: HashMap<String, Entry>, mut leaf: Option<String>) -> Option<Vec<Message>> {
    let mut result = Vec::new();
    while let Some(key) = leaf {
        let entry = tree.remove(&key)?;
        leaf = entry.parent;
        if let Some(m) = entry.value {
            result.push(m)
        }
    }
    result.reverse();
    Some(result)
}

pub(super) fn messages(engine: &str, folder: &Path, raw: &str) -> Option<Vec<Message>> {
    let mut current = false;
    let mut session = None;
    let mut history = Vec::new();
    let mut events = Vec::new();
    let mut tree = HashMap::new();
    let mut leaf = None;
    let mut turns = HashSet::new();
    for (pos, line) in raw
        .lines()
        .filter(|line| !line.trim().is_empty())
        .enumerate()
    {
        if pos >= 100_000 {
            return None;
        }
        let r: Value = serde_json::from_str(line).ok()?;
        r.as_object()?;
        for cwd in [r.get("cwd"), r["payload"].get("cwd")]
            .into_iter()
            .flatten()
        {
            if Path::new(cwd.as_str()?) != folder {
                return None;
            }
            current = true;
        }
        let key = match engine {
            "claude" => r["sessionId"].as_str(),
            "codex" if r["type"] == "session_meta" => r["payload"]["id"].as_str(),
            "pi" if r["type"] == "session" => r["id"].as_str(),
            _ => None,
        };
        if let Some(key) = key {
            if session.as_deref().is_some_and(|s| s != key) {
                return None;
            }
            session = Some(key.to_owned());
        }
        let value = project(engine, &r);
        if engine == "pi" && r["type"] != "session" && r.get("id").is_some() {
            let id = r["id"].as_str()?.to_owned();
            let parent = if r["parentId"].is_null() {
                None
            } else {
                Some(r["parentId"].as_str()?.to_owned())
            };
            if tree.insert(id.clone(), Entry { parent, value }).is_some() {
                return None;
            }
            leaf = Some(id);
        } else if let Some(m) = value {
            if engine == "codex" && r["type"] == "event_msg" {
                events.push((history.len(), m));
            } else {
                turns.insert(m.role.clone());
                history.push(m);
            }
        }
    }
    if !current {
        return None;
    }
    if leaf.is_some() {
        if !history.is_empty() {
            return None;
        }
        history = branch(tree, leaf)?;
    }
    // Older Codex exports may have only event rows for one of the roles.
    if !events.is_empty() {
        let mut ordered = Vec::new();
        let mut remaining = events.into_iter().peekable();
        let mut i = 0;
        for m in history.into_iter().map(Some).chain(std::iter::once(None)) {
            while remaining.peek().is_some_and(|(index, _)| *index == i) {
                let (_, event) = remaining.next()?;
                if !turns.contains(&event.role) {
                    ordered.push(event)
                }
            }
            if let Some(m) = m {
                ordered.push(m)
            }
            i += 1;
        }
        history = ordered;
    }
    let mut selected = VecDeque::new();
    let mut bytes = 0;
    for m in history.into_iter().rev().take(200) {
        bytes += m.text.len();
        if bytes > 2 * 1024 * 1024 {
            break;
        }
        selected.push_front(m)
    }
    (!selected.is_empty()).then(|| selected.into())
}

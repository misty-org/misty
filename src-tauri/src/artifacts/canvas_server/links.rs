// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

use std::collections::HashMap;

use misty_canvas_model::links::{self, UrlPatterns};
use serde_json::{json, Value};

const MOST_BYTES: usize = 64 * 1024 * 1024;

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

type Parts = Vec<(String, Option<String>)>;

#[derive(Default, Clone)]
struct BlockText {
    parts: Parts,
    section: String,
}

fn inline_text(n: &Value, parts: &mut Parts) {
    match s(n, "type") {
        "text" => parts.push((s(n, "text").to_string(), None)),
        links::CANVAS_LINK => parts.push((
            s(&n["attrs"], "label").to_string(),
            Some(s(&n["attrs"], "fileId").to_string()),
        )),
        "mention" => parts.push((format!("@{}", s(&n["attrs"], "label")), None)),
        "hardBreak" => parts.push((" ".into(), None)),
        _ => {
            for c in n["content"].as_array().into_iter().flatten() {
                inline_text(c, parts);
            }
        }
    }
}

fn own_parts(n: &Value) -> Parts {
    let mut parts = vec![];
    for c in n["content"].as_array().into_iter().flatten() {
        inline_text(c, &mut parts);
    }
    parts
}

fn first_parts(nodes: &[Value], depth: usize) -> Option<Parts> {
    if depth > 64 {
        return None;
    }
    for n in nodes {
        if matches!(s(n, "type"), "paragraph" | "heading") {
            return Some(own_parts(n));
        }
        if let Some(p) = n["content"]
            .as_array()
            .and_then(|c| first_parts(c, depth + 1))
        {
            return Some(p);
        }
    }
    None
}

fn first_linking(nodes: &[Value], depth: usize) -> Option<Parts> {
    if depth > 64 {
        return None;
    }
    for n in nodes {
        if matches!(s(n, "type"), "paragraph" | "heading") && s(&n["attrs"], "blockId").is_empty() {
            let parts = own_parts(n);
            if parts.iter().any(|(_, t)| t.is_some()) {
                return Some(parts);
            }
        }
        if let Some(p) = n["content"]
            .as_array()
            .and_then(|c| first_linking(c, depth + 1))
        {
            return Some(p);
        }
    }
    None
}

fn walk(nodes: &[Value], section: &mut String, out: &mut HashMap<String, BlockText>, depth: usize) {
    if depth > 64 {
        return;
    }
    for n in nodes {
        let ty = s(n, "type");
        let id = s(&n["attrs"], "blockId");
        let parts = if ty == "heading" || ty == "paragraph" {
            own_parts(n)
        } else {
            vec![]
        };
        if !id.is_empty() {
            let entry = out.entry(id.to_string()).or_default();
            entry.section = section.clone();
            if !parts.is_empty() {
                entry.parts = parts.clone();
            }
        }
        if ty == "heading" {
            *section = parts.iter().map(|(t, _)| t.as_str()).collect();
        }
        if ty == "heading" || ty == "paragraph" {
            continue;
        }
        let Some(c) = n["content"].as_array() else {
            continue;
        };
        walk(c, section, out, depth + 1);
        if id.is_empty() {
            continue;
        }
        if let Some(first) = first_parts(c, depth + 1) {
            if let Some(e) = out.get_mut(id) {
                if e.parts.is_empty() {
                    e.parts = first;
                }
            }
        }
    }
}

fn source_text(doc: &Value) -> HashMap<String, BlockText> {
    let mut out = HashMap::new();
    let mut section = String::new();
    if let Some(c) = doc["content"].as_array() {
        walk(c, &mut section, &mut out, 0);
        out.insert(
            String::new(),
            BlockText {
                parts: first_linking(c, 0).unwrap_or_default(),
                section: String::new(),
            },
        );
    }
    out
}

fn target_json(t: &links::Target) -> Value {
    let mut v = json!({"id": t.id, "kind": t.kind, "text": t.text});
    if t.level > 0 {
        v["level"] = json!(t.level);
    }
    if let Some(db) = &t.db {
        v["db"] = json!(db);
    }
    v
}

fn index_of(state: &[u8]) -> Result<Value, String> {
    let doc = super::doc::from_state(state)?;
    let value = misty_canvas_model::doc_to_json(&doc);
    drop(doc);
    let extracted = links::extract(&value, &UrlPatterns::default());
    let edges: Vec<Value> = extracted
        .edges
        .iter()
        .map(|e| {
            json!({
                "srcBlock": e.src_block,
                "dstFile": e.dst_file,
                "dstBlock": e.dst_block,
                "dstRow": e.dst_row,
                "kind": e.kind.as_str(),
            })
        })
        .collect();
    let targets: Vec<Value> = links::targets(&value, 500)
        .iter()
        .map(target_json)
        .collect();
    let blocks: serde_json::Map<String, Value> = source_text(&value)
        .into_iter()
        .map(|(id, b)| {
            let parts: Vec<Value> = b.parts.into_iter().map(|(t, f)| json!([t, f])).collect();
            (id, json!({"parts": parts, "section": b.section}))
        })
        .collect();
    let search = misty_canvas_model::search::search_json(
        &value,
        misty_canvas_model::search::Options::default(),
    );
    Ok(json!({
        "title": value["meta"]["title"].as_str().unwrap_or_default(),
        "aliases": links::aliases(&value),
        "edges": edges,
        "targets": targets,
        "lines": links::first_lines(&value, 4),
        "blocks": blocks,
        "search": {
            "blocks": search["blocks"],
            "databases": search["databases"],
            "boards": search["boards"],
        },
    }))
}

#[tauri::command]
pub async fn canvas_links_index(request: tauri::ipc::Request<'_>) -> Result<Value, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("The canvas didn't arrive.".into());
    };
    if bytes.len() > MOST_BYTES {
        return Err("The canvas is too large to read.".into());
    }
    let state = bytes.clone();
    tokio::task::spawn_blocking(move || index_of(&state))
        .await
        .map_err(|_| "The canvas couldn't be read.".to_string())?
}

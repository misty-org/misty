// SPDX-License-Identifier: Apache-2.0

//! A page's rows as the older canvas's blocks, which the exports know how to write as Markdown.

use serde_json::{Value, json};

use super::tree::Block;

fn holding(tag: &str, content: Vec<Value>) -> Value {
    if content.is_empty() {
        json!({ "type": tag })
    } else {
        json!({ "type": tag, "content": content })
    }
}

/// The words of a line or a cell.
fn content(block: &Block) -> Vec<Value> {
    let json = block.json();
    json["content"].as_array().cloned().unwrap_or_default()
}

/// Puts an item at the end of the list before it, or starts one.
fn item(out: &mut Vec<Value>, list: &str, tag: &str, checked: Option<bool>, inside: Vec<Value>) {
    let mut item = holding(tag, inside);
    if let Some(checked) = checked {
        item["attrs"] = json!({ "checked": checked });
    }
    match out.last_mut().filter(|last| last["type"] == list) {
        Some(last) => {
            if let Some(items) = last["content"].as_array_mut() {
                items.push(item);
            }
        }
        None => out.push(json!({ "type": list, "content": [item] })),
    }
}

pub(super) fn blocks<'a>(
    rows: impl Iterator<Item = &'a Block>,
    names: &dyn Fn(&str) -> Option<String>,
) -> Vec<Value> {
    let mut out = Vec::new();
    for row in rows {
        let mut kids = row.blocks();
        let Some(lead) = kids.next() else { continue };
        let below = blocks(kids, names);
        if lead.tag != "line" {
            out.push(alone(lead, names));
            out.extend(below);
            continue;
        }
        let words = holding("paragraph", titled(content(lead), names));
        let with_below = |first: Value| {
            std::iter::once(first)
                .chain(below.clone())
                .collect::<Vec<_>>()
        };
        match lead.attr("kind") {
            "heading" => {
                let mut heading = words;
                heading["type"] = "heading".into();
                let level = lead.json()["attrs"]["level"].as_f64().unwrap_or(1.0) as u64;
                heading["attrs"] = json!({ "level": level.max(1) });
                out.push(heading);
                out.extend(below);
            }
            "bullet" => item(&mut out, "bulletList", "listItem", None, with_below(words)),
            "number" => item(&mut out, "orderedList", "listItem", None, with_below(words)),
            "todo" => {
                let checked = lead.json()["attrs"]["checked"].as_bool().unwrap_or(false);
                item(
                    &mut out,
                    "taskList",
                    "taskItem",
                    Some(checked),
                    with_below(words),
                );
            }
            "toggle" => out.push(json!({
                "type": "toggle",
                "content": [
                    holding("toggleSummary", titled(content(lead), names)),
                    holding("toggleContent", below),
                ],
            })),
            "quote" | "callout" => out.push(holding("blockquote", with_below(words))),
            _ => {
                out.push(words);
                out.extend(below);
            }
        }
    }
    out
}

/// What the Library calls the pages these words link to today.
fn titled(mut content: Vec<Value>, names: &dyn Fn(&str) -> Option<String>) -> Vec<Value> {
    for piece in &mut content {
        if piece["type"] == "canvasLink" {
            let id = piece["attrs"]["fileId"].as_str().unwrap_or_default();
            if let Some(name) = names(id) {
                piece["attrs"]["label"] = name.into();
            }
        }
    }
    content
}

/// Everything that isn't a line of text.
fn alone(lead: &Block, names: &dyn Fn(&str) -> Option<String>) -> Value {
    match lead.tag.as_str() {
        "columns" => {
            let columns = lead
                .blocks()
                .map(|column| holding("column", blocks(column.blocks(), names)))
                .collect();
            holding("columns", columns)
        }
        "divider" => json!({ "type": "horizontalRule" }),
        "file" => {
            let id = lead.attr("fileId");
            let label = names(id).unwrap_or_else(|| "Page".into());
            let link = json!({ "type": "canvasLink", "attrs": { "fileId": id, "label": label } });
            json!({ "type": "paragraph", "content": [link] })
        }
        "math" => {
            let tex = format!("$${}$$", lead.attr("tex"));
            json!({ "type": "paragraph", "content": [{ "type": "text", "text": tex }] })
        }
        _ => lead.json(),
    }
}

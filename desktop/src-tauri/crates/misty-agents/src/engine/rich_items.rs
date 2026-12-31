use std::collections::HashSet;

use serde_json::Value;

use crate::engine::ids::{ItemId, NativeRef};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{ItemBody, ItemStatus};
use crate::engine::output::EngineOutput;

/// Inspect a completed item in `store` and emit any derived rich `ItemBody`
/// variants (`HtmlRender`, `McpApp`, `SecretCard`, `Citation`, `Handoff`).
///
/// Each derived item is attached to `source_id` via `parent_id` and assigned a
/// deterministic `NativeRef::Weak` key so repeated calls for the same source item
/// are idempotent.
pub fn emit_rich_items(
    store: &mut ItemStore,
    source_id: &ItemId,
    now_ms: i64,
    engine_name: &str,
) -> Vec<EngineOutput> {
    let derived = match store.get(source_id).map(|item| &item.body) {
        Some(ItemBody::AssistantMessage { text, .. }) => {
            extract_from_assistant_text(text, engine_name)
        }
        Some(ItemBody::Tool {
            name,
            server,
            output: Some(output),
            ..
        }) => extract_from_tool(server.as_deref(), name, output),
        _ => Vec::new(),
    };

    if derived.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    for (idx, body) in derived.into_iter().enumerate() {
        let native_key = format!("rich:{}:{}:{}", source_id.as_str(), body.kind(), idx);
        let (id, upsert) = store.begin(
            body,
            Some(NativeRef::Weak(native_key)),
            Some(source_id.clone()),
            now_ms,
        );
        if upsert.is_some() {
            out.extend(upsert);
            out.extend(store.complete(&id, ItemStatus::Completed, now_ms));
        }
    }
    out
}

/// Extract rich items (`HtmlRender`, `SecretCard`, `Citation`, `Handoff`) from
/// assistant message text.
pub fn extract_from_assistant_text(text: &str, engine_name: &str) -> Vec<ItemBody> {
    let mut items = Vec::new();
    items.extend(extract_html_renders(text));
    items.extend(extract_secret_cards(text));
    items.extend(extract_citations(text));
    items.extend(extract_handoffs(text, engine_name));
    items
}

/// Extract rich items (`McpApp`, `SecretCard`) from a completed tool result.
pub fn extract_from_tool(server: Option<&str>, tool_name: &str, output: &Value) -> Vec<ItemBody> {
    let mut items = Vec::new();
    items.extend(extract_mcp_apps(server, tool_name, output));
    let mut text_fragments = Vec::new();
    collect_strings(output, &mut text_fragments);
    if !text_fragments.is_empty() {
        let joined = text_fragments.join("\n");
        items.extend(extract_secret_cards(&joined));
    }
    items
}

fn collect_strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => out.push(s.clone()),
        Value::Array(arr) => {
            for v in arr {
                collect_strings(v, out);
            }
        }
        Value::Object(map) => {
            for v in map.values() {
                collect_strings(v, out);
            }
        }
        _ => {}
    }
}

fn extract_html_renders(text: &str) -> Vec<ItemBody> {
    let mut results = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            let info = rest.trim();
            let lang = info
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(lang.as_str(), "html" | "html-render" | "svg") {
                let (title, height) = parse_fence_attrs(info);
                let start = i + 1;
                let mut end = start;
                while end < lines.len() && !lines[end].trim_start().starts_with("```") {
                    end += 1;
                }
                if end < lines.len() {
                    let body = lines[start..end].join("\n");
                    let body_trimmed = body.trim();
                    if !body_trimmed.is_empty() {
                        results.push(ItemBody::HtmlRender {
                            html: body_trimmed.to_owned(),
                            title,
                            height,
                        });
                    }
                    i = end + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    results
}

fn parse_fence_attrs(info: &str) -> (Option<String>, Option<u32>) {
    let title = extract_attr(info, "title");
    let height = extract_attr(info, "height").and_then(|v| v.parse::<u32>().ok());
    (title, height)
}

fn extract_attr(input: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=");
    let pos = input.find(&needle)?;
    let rest = &input[pos + needle.len()..];
    if let Some(after_quote) = rest.strip_prefix('"') {
        let end = after_quote.find('"')?;
        return Some(after_quote[..end].to_owned());
    }
    if let Some(after_quote) = rest.strip_prefix('\'') {
        let end = after_quote.find('\'')?;
        return Some(after_quote[..end].to_owned());
    }
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '>' || c == ']' || c == ')')
        .unwrap_or(rest.len());
    let val = &rest[..end];
    (!val.is_empty()).then(|| val.to_owned())
}

fn extract_mcp_apps(server: Option<&str>, tool_name: &str, output: &Value) -> Vec<ItemBody> {
    // The app is asked for its tool by the name its own server gave it.
    let tool_name = server
        .and_then(|server| {
            tool_name
                .strip_prefix("mcp__")?
                .strip_prefix(server)?
                .strip_prefix("__")
        })
        .unwrap_or(tool_name);
    let mut apps = Vec::new();
    let mut seen_uris = HashSet::new();

    // 1. Check `_meta.ui` / `meta.ui` / `ui` object payloads
    let meta_ui = output
        .pointer("/_meta/ui")
        .or_else(|| output.pointer("/meta/ui"))
        .or_else(|| output.pointer("/ui"));

    let direct_uri = meta_ui
        .and_then(|ui| {
            ui.get("resourceUri")
                .or_else(|| ui.get("uri"))
                .and_then(Value::as_str)
        })
        .or_else(|| {
            output
                .pointer("/_meta/ui~1resourceUri")
                .and_then(Value::as_str)
        })
        .or_else(|| output.get("appUri").and_then(Value::as_str));

    if let Some(uri) = direct_uri {
        if !uri.is_empty() && seen_uris.insert(uri.to_owned()) {
            let resolved_server = server
                .map(str::to_owned)
                .or_else(|| {
                    meta_ui
                        .and_then(|ui| ui.get("server"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| "mcp".to_owned());
            let state = meta_ui
                .and_then(|ui| ui.get("state"))
                .or_else(|| output.get("structuredContent"))
                .or_else(|| output.get("state"))
                .cloned()
                .unwrap_or_else(|| output.clone());
            apps.push(ItemBody::McpApp {
                server: resolved_server,
                app_uri: uri.to_owned(),
                tool_name: tool_name.to_owned(),
                state,
            });
        }
    }

    // 2. Check MCP content array for `ui://` resource entries
    if let Some(content) = output.get("content").and_then(Value::as_array) {
        for entry in content {
            let uri = entry
                .pointer("/resource/uri")
                .or_else(|| entry.get("uri"))
                .and_then(Value::as_str);
            if let Some(uri) = uri.filter(|u| u.starts_with("ui://")) {
                if seen_uris.insert(uri.to_owned()) {
                    let resolved_server = server.unwrap_or("mcp").to_owned();
                    let state = entry
                        .pointer("/resource/text")
                        .and_then(Value::as_str)
                        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                        .or_else(|| entry.get("resource").cloned())
                        .unwrap_or_else(|| output.clone());
                    apps.push(ItemBody::McpApp {
                        server: resolved_server,
                        app_uri: uri.to_owned(),
                        tool_name: tool_name.to_owned(),
                        state,
                    });
                }
            }
        }
    }

    apps
}

const SECRET_SCHEMES: &[(&str, &str)] = &[
    ("op://", "1password"),
    ("vault://", "vault"),
    ("aws-sm://", "aws-secrets-manager"),
];

fn extract_secret_cards(text: &str) -> Vec<ItemBody> {
    let mut cards = Vec::new();
    let mut seen = HashSet::new();

    for &(scheme, provider) in SECRET_SCHEMES {
        let mut search_from = 0;
        while let Some(rel) = text[search_from..].find(scheme) {
            let start = search_from + rel;
            let rest = &text[start..];
            let end = rest
                .find(|c: char| {
                    c.is_whitespace()
                        || matches!(c, '"' | '\'' | '`' | ')' | ']' | '}' | '>' | ',' | ';')
                })
                .unwrap_or(rest.len());
            let reference = rest[..end].trim_end_matches(['.', '!', '?', ':']);
            let path_part = &reference[scheme.len()..];
            if !path_part.is_empty() && seen.insert(reference.to_owned()) {
                let segments: Vec<&str> = path_part.split('/').filter(|s| !s.is_empty()).collect();
                let label = if segments.len() >= 2 {
                    format!(
                        "{} / {}",
                        segments[segments.len() - 2],
                        segments[segments.len() - 1]
                    )
                } else {
                    path_part.to_owned()
                };
                cards.push(ItemBody::SecretCard {
                    reference: reference.to_owned(),
                    provider: provider.to_owned(),
                    label,
                    redacted: true,
                });
            }
            search_from = start + end.max(scheme.len());
        }
    }

    cards
}

fn extract_citations(text: &str) -> Vec<ItemBody> {
    let mut citations = Vec::new();

    // Form 1: <cite source="id" location="loc">quote</cite>
    let mut search_from = 0;
    while let Some(rel) = text[search_from..].find("<cite ") {
        let start = search_from + rel;
        let rest = &text[start..];
        let Some(tag_end) = rest.find('>') else {
            break;
        };
        let header = &rest[..tag_end];
        let after_tag = &rest[tag_end + 1..];
        let Some(close_pos) = after_tag.find("</cite>") else {
            break;
        };
        let quote = after_tag[..close_pos].trim();
        if let Some(source_id) = extract_attr(header, "source") {
            if !quote.is_empty() {
                citations.push(ItemBody::Citation {
                    source_id,
                    quote: quote.to_owned(),
                    location: extract_attr(header, "location"),
                });
            }
        }
        search_from = start + tag_end + 1 + close_pos + "</cite>".len();
    }

    // Form 2: [cite:source_id] "quote" (optional location)
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(after_prefix) = trimmed.strip_prefix("[cite:") else {
            continue;
        };
        let Some(close_bracket) = after_prefix.find(']') else {
            continue;
        };
        let source_id = after_prefix[..close_bracket].trim();
        if source_id.is_empty() {
            continue;
        }
        let remainder = after_prefix[close_bracket + 1..].trim();
        let (quote, location) = if let Some(after_open) = remainder.strip_prefix('"') {
            if let Some(close_quote) = after_open.find('"') {
                let q = after_open[..close_quote].trim();
                let tail = after_open[close_quote + 1..].trim();
                let loc = tail
                    .strip_prefix('(')
                    .and_then(|s| s.strip_suffix(')'))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                (q, loc)
            } else {
                (remainder, None)
            }
        } else {
            (remainder, None)
        };
        if !quote.is_empty() {
            citations.push(ItemBody::Citation {
                source_id: source_id.to_owned(),
                quote: quote.to_owned(),
                location,
            });
        }
    }

    citations
}

fn extract_handoffs(text: &str, default_from_engine: &str) -> Vec<ItemBody> {
    let mut handoffs = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();

        // Form 1: <!-- handoff: claude -> codex (tokens=1200) --> summary
        if let Some(after_open) = trimmed.strip_prefix("<!-- handoff:") {
            if let Some(close_pos) = after_open.find("-->") {
                let header = after_open[..close_pos].trim();
                let summary = after_open[close_pos + 3..].trim();
                if let Some((from_raw, to_rest)) = header.split_once("->") {
                    let from_engine = from_raw.trim();
                    let (to_raw, tokens) = if let Some((t, meta)) = to_rest.split_once('(') {
                        let tok = extract_attr(meta, "tokens").and_then(|v| v.parse::<u64>().ok());
                        (t.trim(), tok)
                    } else {
                        (to_rest.trim(), None)
                    };
                    if !from_engine.is_empty() && !to_raw.is_empty() {
                        handoffs.push(ItemBody::Handoff {
                            from_engine: from_engine.to_owned(),
                            to_engine: to_raw.to_owned(),
                            summary: summary.to_owned(),
                            context_tokens: tokens,
                        });
                    }
                }
            }
            continue;
        }

        // Form 2: [handoff from=claude to=codex tokens=1200] summary
        if let Some(after_open) = trimmed.strip_prefix("[handoff ") {
            if let Some(close_pos) = after_open.find(']') {
                let header = &after_open[..close_pos];
                let summary = after_open[close_pos + 1..].trim();
                if let Some(to_engine) = extract_attr(header, "to") {
                    let from_engine = extract_attr(header, "from")
                        .unwrap_or_else(|| default_from_engine.to_owned());
                    let context_tokens =
                        extract_attr(header, "tokens").and_then(|v| v.parse::<u64>().ok());
                    handoffs.push(ItemBody::Handoff {
                        from_engine,
                        to_engine,
                        summary: summary.to_owned(),
                        context_tokens,
                    });
                }
            }
        }
    }

    handoffs
}

#[cfg(test)]
#[path = "rich_items_tests.rs"]
mod tests;

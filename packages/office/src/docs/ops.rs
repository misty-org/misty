//! High-level Docs read, find (all passages + clear selection), combined
//! non-defaulting formatting, and headless PNG page rendering.

use std::collections::HashSet;

use serde_json::{json, Value};

use super::{parse_hex_rgb, wasm_err, DocSession};

/// Reads the document's full text, outline, comments, and stats without mutating it.
pub(super) fn read_document(session: &DocSession) -> Value {
    let first = session.doc.first_position();
    let last = session.doc.last_position();
    let full_text =
        session
            .doc
            .copy_text(&first.node(), first.offset(), &last.node(), last.offset());
    let stats = session.doc.document_stats();
    let outline: Vec<Value> = session
        .doc
        .document_outline()
        .into_iter()
        .filter_map(|row| {
            let mut parts = row.splitn(4, '\t');
            let level = parts.next()?.parse::<u32>().ok()?;
            let node = parts.next()?.to_string();
            let collapsed = parts.next()? == "1";
            let text = parts.next()?.to_string();
            Some(json!({
                "level": level,
                "node": node,
                "collapsed": collapsed,
                "text": text,
            }))
        })
        .collect();
    let comments: Value =
        serde_json::from_str(&session.doc.list_comments()).unwrap_or_else(|_| json!([]));
    json!({
        "text": full_text,
        "pageCount": session.doc.page_count(),
        "words": stats.words(),
        "characters": stats.characters(),
        "paragraphs": stats.paragraphs(),
        "outline": outline,
        "comments": comments,
    })
}

/// Finds ALL occurrences of `query` in the document, returns match count +
/// matching passages, and clears selection afterward so a subsequent `insertText`
/// never silently overwrites matched text.
pub(super) fn find_passages(session: &mut DocSession, payload: &Value) -> Result<Value, String> {
    if let Some(obj) = payload.as_object() {
        for key in obj.keys() {
            if !matches!(key.as_str(), "query" | "matchCase" | "forward") {
                return Err(format!("Unknown parameter `{key}` for docs `find`."));
            }
        }
    }
    let query = payload
        .get("query")
        .and_then(Value::as_str)
        .ok_or_else(|| "Missing required `query` for docs `find`.".to_owned())?;
    if query.is_empty() {
        return Err("Search `query` cannot be empty.".to_owned());
    }
    let match_case = payload
        .get("matchCase")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let first = session.doc.first_position();
    let mut cur_node = first.node();
    let mut cur_off = first.offset();
    let mut seen: HashSet<(String, u32, String, u32)> = HashSet::new();
    let mut matches: Vec<Value> = Vec::new();
    let mut first_end: Option<(String, u32)> = None;

    for _ in 0..1000 {
        let m = session
            .doc
            .find_text(query, &cur_node, cur_off, true, match_case);
        if !m.found() {
            break;
        }
        let s_node = m.start_node();
        let s_off = m.start_offset();
        let e_node = m.end_node();
        let e_off = m.end_offset();
        let key = (s_node.clone(), s_off, e_node.clone(), e_off);
        if !seen.insert(key) {
            break;
        }
        if first_end.is_none() {
            first_end = Some((e_node.clone(), e_off));
        }
        let matched_text = session.doc.copy_text(&s_node, s_off, &e_node, e_off);
        let para_len = session.doc.paragraph_length(&s_node);
        let passage = session.doc.copy_text(&s_node, 0, &s_node, para_len);
        matches.push(json!({
            "startNode": s_node,
            "startOffset": s_off,
            "endNode": e_node,
            "endOffset": e_off,
            "matchedText": matched_text,
            "passage": passage,
        }));
        cur_node = e_node;
        cur_off = e_off;
    }

    // Clear selection after `find` (always leave a collapsed caret) so a subsequent
    // `insertText` never silently overwrites matched text.
    if let Some((end_node, end_off)) = first_end {
        session.set_caret(end_node, end_off);
    } else if !session.is_collapsed() {
        let focus_node = session.focus_node.clone();
        let focus_off = session.focus_offset;
        session.set_caret(focus_node, focus_off);
    }

    let count = matches.len();
    Ok(json!({
        "found": count > 0,
        "count": count,
        "matches": matches,
        "changed": false,
        "ids": [],
    }))
}

/// Combined formatting action that touches ONLY explicitly provided fields
/// (never injects silent 11pt or `#000000` defaults) and rejects unknown keys.
pub(super) fn apply_format(
    session: &mut DocSession,
    payload: &Value,
) -> Result<(Vec<u32>, usize), String> {
    let obj = payload
        .as_object()
        .ok_or_else(|| "Format payload must be a JSON object.".to_owned())?;
    const ALLOWED_KEYS: &[&str] = &[
        "bold",
        "italic",
        "underline",
        "strike",
        "font",
        "family",
        "points",
        "fontSize",
        "color",
        "hex",
        "highlight",
        "vertAlign",
        "align",
        "style",
    ];
    for key in obj.keys() {
        if !ALLOWED_KEYS.contains(&key.as_str()) {
            return Err(format!("Unknown formatting field `{key}`."));
        }
    }
    if obj.is_empty() {
        return Err("Format action requires at least one formatting field.".to_owned());
    }

    let mut dirty = Vec::new();
    let mut applied = 0usize;

    let bold = read_opt_bool(obj, "bold")?;
    let italic = read_opt_bool(obj, "italic")?;
    let underline = read_opt_bool(obj, "underline")?;
    let strike = read_opt_bool(obj, "strike")?;
    if bold.is_some() || italic.is_some() || underline.is_some() || strike.is_some() {
        if session.is_collapsed() {
            if let Some(v) = bold {
                session.pending.bold = Some(v);
            }
            if let Some(v) = italic {
                session.pending.italic = Some(v);
            }
            if let Some(v) = underline {
                session.pending.underline = Some(v);
            }
            if let Some(v) = strike {
                session.pending.strike = Some(v);
            }
        } else {
            let res = wasm_err(session.doc.format_selection(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                bold,
                italic,
                underline,
                strike,
            ))?;
            dirty.extend(res.dirty_pages());
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        applied += 1;
    }

    if let Some(val) = obj.get("font").or_else(|| obj.get("family")) {
        let family = val
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Font family must be a non-empty string.".to_owned())?
            .to_owned();
        if session.is_collapsed() {
            session.pending.font = Some(family);
        } else {
            let res = wasm_err(session.doc.set_font(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                family,
            ))?;
            dirty.extend(res.dirty_pages());
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        applied += 1;
    }

    if let Some(val) = obj.get("points").or_else(|| obj.get("fontSize")) {
        let pts = val
            .as_f64()
            .filter(|p| p.is_finite() && *p >= 1.0 && *p <= 400.0)
            .ok_or_else(|| "Font size `points` must be a number between 1 and 400.".to_owned())?
            as f32;
        if session.is_collapsed() {
            session.pending.size_half_points = Some((pts * 2.0).round() as u32);
        } else {
            let res = wasm_err(session.doc.set_font_size(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                pts,
            ))?;
            dirty.extend(res.dirty_pages());
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        applied += 1;
    }

    if let Some(val) = obj.get("color").or_else(|| obj.get("hex")) {
        let hex = val
            .as_str()
            .ok_or_else(|| "Text color must be a hex string like `#1A2B3C`.".to_owned())?;
        let (r, g, b) = parse_hex_rgb(hex)?;
        if session.is_collapsed() {
            session.pending.color = Some(hex.trim().to_owned());
        } else {
            let res = wasm_err(session.doc.set_text_color(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                r,
                g,
                b,
            ))?;
            dirty.extend(res.dirty_pages());
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        applied += 1;
    }

    if let Some(val) = obj.get("highlight") {
        let name = val
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "Highlight must be a non-empty color name.".to_owned())?;
        if session.is_collapsed() {
            session.pending.highlight = Some(name.to_owned());
        } else {
            let res = wasm_err(session.doc.set_highlight(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                name,
            ))?;
            dirty.extend(res.dirty_pages());
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        applied += 1;
    }

    if let Some(val) = obj.get("vertAlign") {
        let which = val
            .as_str()
            .filter(|s| matches!(*s, "baseline" | "super" | "sub"))
            .ok_or_else(|| "Vertical align must be `baseline`, `super`, or `sub`.".to_owned())?;
        if session.is_collapsed() {
            session.pending.vert_align = Some(which.to_owned());
        } else {
            let res = wasm_err(session.doc.set_vert_align(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                which,
            ))?;
            dirty.extend(res.dirty_pages());
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        applied += 1;
    }

    if let Some(val) = obj.get("align") {
        let align = val
            .as_str()
            .filter(|s| {
                matches!(
                    *s,
                    "start" | "left" | "center" | "right" | "end" | "justify"
                )
            })
            .ok_or_else(|| {
                "Alignment must be `start`, `left`, `center`, `right`, `end`, or `justify`."
                    .to_owned()
            })?;
        let res = wasm_err(session.doc.set_alignment(
            &session.anchor_node,
            session.anchor_offset,
            &session.focus_node,
            session.focus_offset,
            align,
        ))?;
        dirty.extend(res.dirty_pages());
        session.revision = res.revision().max(session.revision.saturating_add(1));
        applied += 1;
    }

    if let Some(val) = obj.get("style") {
        let name = val
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "Paragraph style must be a non-empty string.".to_owned())?;
        let res = wasm_err(session.doc.set_paragraph_style(
            &session.anchor_node,
            session.anchor_offset,
            &session.focus_node,
            session.focus_offset,
            name,
        ))?;
        dirty.extend(res.dirty_pages());
        session.revision = res.revision().max(session.revision.saturating_add(1));
        applied += 1;
    }

    Ok((dirty, applied))
}

fn read_opt_bool(obj: &serde_json::Map<String, Value>, key: &str) -> Result<Option<bool>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("Formatting field `{key}` must be a boolean.")),
    }
}

/// Replaces one or all occurrences of `query` in the document, returning `{ replaced, count, changed, ids }`.
pub(super) fn replace_text(
    session: &mut DocSession,
    payload: &Value,
) -> Result<(Vec<u32>, Value), String> {
    let query = payload
        .get("query")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Missing or empty `query` for docs `replace`.".to_owned())?;
    let replacement = payload
        .get("replacement")
        .and_then(Value::as_str)
        .ok_or_else(|| "Missing `replacement` string for docs `replace`.".to_owned())?;
    let match_case = payload["matchCase"].as_bool().unwrap_or(false);
    let replace_all = payload["all"].as_bool().unwrap_or(false);
    let mut dirty_pages = Vec::new();
    let mut count = 0u32;

    if replace_all {
        let first = session.doc.first_position();
        let mut cur_node = first.node();
        let mut cur_off = first.offset();
        for _ in 0..500 {
            let m = session
                .doc
                .find_text(query, &cur_node, cur_off, true, match_case);
            if !m.found() {
                break;
            }
            let res = wasm_err(session.doc.replace_selection(
                &m.start_node(),
                m.start_offset(),
                &m.end_node(),
                m.end_offset(),
                replacement.to_string(),
            ))?;
            dirty_pages.extend(session.apply_edit_result(&res));
            cur_node = res.node();
            cur_off = res.offset();
            count += 1;
        }
    } else {
        let selected = if session.is_collapsed() {
            String::new()
        } else {
            session.doc.copy_text(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
            )
        };
        let matches_current = if match_case {
            selected == query
        } else {
            selected.eq_ignore_ascii_case(query)
        };
        if matches_current && !selected.is_empty() {
            let res = wasm_err(session.doc.replace_selection(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                replacement.to_string(),
            ))?;
            dirty_pages = session.apply_edit_result(&res);
            count = 1;
        } else {
            let first = session.doc.first_position();
            let next =
                session
                    .doc
                    .find_text(query, &first.node(), first.offset(), true, match_case);
            if next.found() {
                let res = wasm_err(session.doc.replace_selection(
                    &next.start_node(),
                    next.start_offset(),
                    &next.end_node(),
                    next.end_offset(),
                    replacement.to_string(),
                ))?;
                dirty_pages = session.apply_edit_result(&res);
                count = 1;
            }
        }
    }

    Ok((
        dirty_pages,
        json!({ "replaced": count, "count": count, "changed": count > 0, "ids": [] }),
    ))
}

/// Renders a single document page (0-indexed) to real PNG image bytes.
pub(super) fn render_page_png_bytes(
    session: &mut DocSession,
    page_index: u32,
    width_px: u32,
) -> Result<Vec<u8>, String> {
    let page_count = session.doc.page_count();
    if page_index >= page_count {
        return Err(format!(
            "Page index {page_index} out of range (document has {page_count} page(s))."
        ));
    }
    let paper = wasm_err(session.doc.page_size(page_index))?
        .width_twip()
        .max(1);
    let dpi = width_px.clamp(64, 4096) as f32 * 1440.0 / paper as f32;
    let bitmap = wasm_err(session.doc.render_page(page_index, dpi))?;
    let rgba = bitmap.rgba().0;
    let rgb: Vec<u8> = rgba
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, bitmap.width_px(), bitmap.height_px());
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&rgb))
        .map_err(|e| format!("Failed to encode rendered Docs page PNG: {e}"))?;
    Ok(out)
}

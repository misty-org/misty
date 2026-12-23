//! What the phone needs of a document beyond the shared actions: a light description of it, its
//! reading layout, and its pages as pictures.

use serde_json::{json, Value};

use super::{actions, parse_json_or_empty, sessions, wasm_err, DocSession};

fn with<T>(id: &str, job: impl FnOnce(&mut DocSession) -> Result<T, String>) -> Result<T, String> {
    let mut guard = sessions().lock().map_err(|_| "Docs engine is busy.")?;
    job(guard.get_mut(id).ok_or("This document isn't open.")?)
}

/// Lets go of a document whose last call broke, so the others stay usable.
pub(crate) fn drop_broken(id: &str) {
    sessions().clear_poison();
    if let Ok(mut guard) = sessions().lock() {
        guard.remove(id);
    }
}

pub(crate) fn info(id: &str) -> Result<Value, String> {
    with(id, |session| Ok(info_of(session)))
}

fn info_of(session: &DocSession) -> Value {
    let doc = &session.doc;
    let pages: Vec<Value> = (0..doc.page_count())
        .filter_map(|index| doc.page_size(index).ok())
        .enumerate()
        .map(|(index, size)| {
            let wide = parse_json_or_empty(&doc.reflow_table_overflows(index as u32), json!([]));
            json!({ "width": size.width_twip(), "height": size.height_twip(), "wideTables": wide })
        })
        .collect();
    let outline: Vec<Value> = doc
        .document_outline()
        .into_iter()
        .filter_map(|row| {
            let mut parts = row.splitn(4, '\t');
            let level = parts.next()?.parse::<u32>().ok()?;
            let node = parts.next()?.to_string();
            let place = doc.caret_rect(&node, 0);
            let (page, y) = (place.first().unwrap_or(&1), place.get(2).unwrap_or(&0));
            let text = parts.nth(1)?.to_string();
            Some(json!({ "level": level, "page": page, "y": y, "text": text }))
        })
        .collect();
    let layout = parse_json_or_empty(&doc.layout_view(), json!({}));
    json!({
        "pages": pages,
        "outline": outline,
        "reading": layout["reflow"].as_bool().unwrap_or(false),
        "words": doc.document_stats().words(),
        "canUndo": doc.can_undo(),
        "canRedo": doc.can_redo(),
        "revision": session.revision,
    })
}

/// Lays the text out as one column `width` wide, or as the document's own pages for no width. This
/// changes only how it is shown: the file, undo and saving never see it.
pub(crate) fn lay_out(id: &str, width: i32, height: i32, gutter: i32) -> Result<Value, String> {
    with(id, |session| {
        wasm_err(session.doc.set_layout_view(width, height, gutter))?;
        Ok(info_of(session))
    })
}

pub(crate) fn act(id: &str, action: &str, payload: &Value) -> Result<Value, String> {
    with(id, |session| {
        let (mut dirty, extra) = match action {
            "type" => type_over(session, payload)?,
            "select" => {
                select(session, payload);
                (Vec::new(), Value::Null)
            }
            "holdEnd" => {
                hold_end(session, payload["end"].as_bool().unwrap_or(true))?;
                (Vec::new(), Value::Null)
            }
            "toggleCheck" => toggle_check(session, payload)?,
            "setLink" => set_link(session, payload["url"].as_str().unwrap_or("").trim())?,
            "scaleObject" => scale_object(session, payload["by"].as_f64().unwrap_or(1.0))?,
            "deleteObject" => match session.selected_object.take() {
                Some(object) => {
                    let done = wasm_err(session.doc.delete_object(&object))?;
                    (session.apply_edit_result(&done), Value::Null)
                }
                None => (Vec::new(), Value::Null),
            },
            _ => actions::dispatch_action(session, action, payload)?,
        };
        dirty.sort_unstable();
        dirty.dedup();
        Ok(json!({
            "info": info_of(session),
            "dirtyPages": dirty,
            "extra": extra,
            "writing": writing_of(session),
        }))
    })
}

/// The bytes that `units` of UTF-16, which is how the keyboard counts, take in `text`.
fn bytes_of(text: &str, units: usize) -> u32 {
    let mut left = units;
    for (at, letter) in text.char_indices() {
        if left < letter.len_utf16() {
            return at as u32;
        }
        left -= letter.len_utf16();
    }
    text.len() as u32
}

fn units_of(text: &str, bytes: u32) -> usize {
    text.char_indices()
        .take_while(|(at, _)| *at < bytes as usize)
        .map(|(_, letter)| letter.len_utf16())
        .sum()
}

fn paragraph_of(session: &DocSession, node: &str) -> String {
    let doc = &session.doc;
    doc.copy_text(node, 0, node, doc.paragraph_length(node))
}

/// The paragraph the keyboard has, and where in it the selection ends. A selection made backward has
/// its caret in an earlier one, but writing goes on before what follows the selection.
fn written(session: &DocSession) -> (String, u32) {
    session
        .doc
        .selection_edge(
            &session.anchor_node,
            session.anchor_offset,
            &session.focus_node,
            session.focus_offset,
            true,
        )
        .map_or_else(
            |_| (session.focus_node.clone(), session.focus_offset),
            |end| (end.node(), end.offset()),
        )
}

/// Selects `start..end` of the paragraph the keyboard has.
fn select(session: &mut DocSession, payload: &Value) {
    let (node, _) = written(session);
    let text = paragraph_of(session, &node);
    let at = |name: &str| bytes_of(&text, payload[name].as_u64().unwrap_or(0) as usize);
    let (start, end) = (at("start"), at("end"));
    if (session.anchor_offset, session.focus_offset) == (start, end) && session.anchor_node == node
    {
        return;
    }
    session.set_caret(node, end);
    session.anchor_offset = start;
    session.selected_object = None;
    session.typing_session = session.typing_session.wrapping_add(1);
}

/// Replaces `start..end` of the caret's paragraph with what the keyboard put there. `back` is a
/// backspace with nothing before it in the paragraph.
fn type_over(session: &mut DocSession, payload: &Value) -> Result<(Vec<u32>, Value), String> {
    let mut dirty = Vec::new();
    let mut run = |session: &mut DocSession, action: &str, payload: Value| {
        actions::dispatch_action(session, action, &payload).map(|(pages, _)| dirty.extend(pages))
    };
    session.selected_object = None;
    let list = |session: &DocSession| session.doc.list_style_at(&session.focus_node);
    if payload["back"].as_bool() == Some(true) {
        if !session.is_collapsed() {
            run(session, "key", json!({ "kind": "backspace" }))?;
        } else if !list(session).is_empty() {
            run(session, "toggleList", json!({ "kind": list(session) }))?;
        } else {
            let first = session.doc.first_position();
            if (first.node(), first.offset()) != (session.focus_node.clone(), session.focus_offset)
            {
                run(session, "key", json!({ "kind": "backspace" }))?;
            }
        }
        return Ok((dirty, Value::Null));
    }
    // A selection over several paragraphs is replaced as it is: the keyboard only knows one.
    if session.anchor_node == session.focus_node {
        select(session, payload);
    }
    let text = payload["text"].as_str().unwrap_or("").replace('\r', "");
    if text.is_empty() {
        if !session.is_collapsed() {
            run(session, "key", json!({ "kind": "backspace" }))?;
        }
    } else if text == "\n" && session.is_collapsed() {
        let empty = session.doc.paragraph_length(&session.focus_node) == 0;
        if empty && !list(session).is_empty() {
            run(session, "toggleList", json!({ "kind": list(session) }))?;
        } else {
            run(session, "key", json!({ "kind": "enter" }))?;
        }
    } else if text.contains('\n') {
        run(session, "pasteText", json!({ "text": text }))?;
    } else {
        run(session, "insertText", json!({ "text": text }))?;
    }
    Ok((dirty, Value::Null))
}

/// Makes the selected picture larger or smaller where it is. The reading column shows it in another
/// place and size than the document's own pages, so only how much it grew says what is meant.
fn scale_object(session: &mut DocSession, by: f64) -> Result<(Vec<u32>, Value), String> {
    let Some(object) = session.selected_object.clone() else {
        return Ok((Vec::new(), Value::Null));
    };
    let extent = session.doc.object_extent(&object);
    let [width, height] = extent[..] else {
        return Err("This can't be resized.".into());
    };
    let mut done = session
        .doc
        .set_object_extent(&object, width * by, height * by);
    // A group is resized with its place, which only the document's own pages show.
    let layout = parse_json_or_empty(&session.doc.layout_view(), json!({}));
    if done.is_err() && layout["reflow"].as_bool() != Some(true) {
        if let [_, x, y, wide, high, ..] = session.doc.object_rect(&object)[..] {
            let emu = |twips: i32| f64::from(twips) * 635.0;
            let (wide, high) = (emu(wide) * by, emu(high) * by);
            done = session
                .doc
                .resize_object(&object, emu(x), emu(y), wide, high);
        }
    }
    let done = wasm_err(done)?;
    session.revision = done.revision().max(session.revision.saturating_add(1));
    Ok((done.dirty_pages(), Value::Null))
}

/// Takes hold of one end of the selection, so the next point given moves that end.
fn hold_end(session: &mut DocSession, end: bool) -> Result<(), String> {
    let edge = |after: bool| {
        wasm_err(session.doc.selection_edge(
            &session.anchor_node,
            session.anchor_offset,
            &session.focus_node,
            session.focus_offset,
            after,
        ))
    };
    let (still, held) = (edge(!end)?, edge(end)?);
    session.anchor_node = still.node();
    session.anchor_offset = still.offset();
    session.focus_node = held.node();
    session.focus_offset = held.offset();
    Ok(())
}

/// Ticks the checkbox at a point, and says whether there was one.
fn toggle_check(session: &mut DocSession, payload: &Value) -> Result<(Vec<u32>, Value), String> {
    let at = |name: &str| payload[name].as_i64().unwrap_or(0);
    let (page, x, y) = (at("page"), at("xTwip"), at("yTwip"));
    let marks = parse_json_or_empty(&session.doc.checklist_markers(), json!([]));
    let node = marks.as_array().and_then(|marks| {
        let hit = marks.iter().find(|mark| {
            let side = |name: &str| mark[name].as_i64().unwrap_or(0);
            // A finger is wider than the box, so it may land a little outside it.
            side("page") == page
                && (side("x") - 120..=side("x") + side("w") + 60).contains(&x)
                && (side("y") - 60..=side("y") + side("h") + 60).contains(&y)
        })?;
        Some(hit["node"].as_str()?.to_string())
    });
    let Some(node) = node else {
        return Ok((Vec::new(), json!({ "ticked": false })));
    };
    let done = wasm_err(session.doc.toggle_checklist_item(&node))?;
    session.revision = done.revision().max(session.revision.saturating_add(1));
    Ok((done.dirty_pages(), json!({ "ticked": true })))
}

pub(crate) fn writing(id: &str) -> Result<Value, String> {
    with(id, |session| Ok(writing_of(session)))
}

/// Where writing goes on: the caret's paragraph and place, what is selected and how it looks.
fn writing_of(session: &DocSession) -> Value {
    let doc = &session.doc;
    let (anchor, focus) = (&session.anchor_node, &session.focus_node);
    let (from, to) = (session.anchor_offset, session.focus_offset);
    let still = session.is_collapsed();
    let place = |rect: &[i32]| match rect {
        [page, x, y, width, height, ..] => {
            json!({ "page": page, "x": x, "y": y, "width": width, "height": height })
        }
        _ => Value::Null,
    };
    let selected: Vec<Value> = if still {
        Vec::new()
    } else {
        doc.selection_rects(anchor, from, focus, to)
            .chunks_exact(5)
            .map(place)
            .collect()
    };
    let (marks, run) = if still {
        (doc.caret_format(focus, to), doc.caret_run_style(focus, to))
    } else {
        (
            doc.selection_format(anchor, from, focus, to),
            doc.selection_run_style(anchor, from, focus, to),
        )
    };
    let next = &session.pending;
    let size = next.size_half_points.map(|half| half as f32 / 2.0);
    let (written, end) = written(session);
    let text = paragraph_of(session, &written);
    let object = session
        .selected_object
        .as_ref()
        .map(|object| place(&doc.object_rect(object)));
    let style = doc.paragraph_style_at(focus);
    json!({
        "node": written,
        "end": units_of(&text, end),
        // Absent when the selection begins in another paragraph.
        "start": (anchor == focus).then(|| units_of(&text, from.min(to))),
        "text": text,
        "caret": place(&doc.caret_rect(focus, to)),
        "selected": selected,
        "object": object,
        "inTable": doc.table_info(focus).found(),
        "link": link_of(session),
        "format": {
            "bold": next.bold.unwrap_or_else(|| marks.bold()),
            "italic": next.italic.unwrap_or_else(|| marks.italic()),
            "underline": next.underline.unwrap_or_else(|| marks.underline()),
            "strike": next.strike.unwrap_or_else(|| marks.strike()),
            "size": size.unwrap_or_else(|| run.size_points()),
            "color": next.color.clone().unwrap_or_else(|| run.color()),
            "highlight": next.highlight.clone().unwrap_or_else(|| run.highlight()),
            "align": doc.alignment_at(focus, to),
            "list": doc.list_style_at(focus),
            "style": if style.is_empty() { "Normal".to_string() } else { style },
        },
    })
}

/// The address the caret is in, if it is in a link.
fn link_of(session: &DocSession) -> Option<String> {
    [-30, 30]
        .into_iter()
        .find_map(|side| link_beside(session, session.focus_offset, side))
}

/// The address of the link `side` twips from a place in the caret's paragraph.
fn link_beside(session: &DocSession, offset: u32, side: i32) -> Option<String> {
    let spot = session.doc.caret_rect(&session.focus_node, offset);
    let [page, x, y, _, height, ..] = spot[..] else {
        return None;
    };
    let link = session.doc.link_at(page as u32, x + side, y + height / 2)?;
    (link.kind() == "external").then(|| link.url())
}

/// Points what is selected at an address, or the whole link the caret is in. No address takes the
/// link away and leaves its words.
fn set_link(session: &mut DocSession, url: &str) -> Result<(Vec<u32>, Value), String> {
    let mut dirty = Vec::new();
    let still = session.is_collapsed();
    if let Some(now) = link_of(session) {
        let text = paragraph_of(session, &session.focus_node);
        let caret = session.focus_offset.min(text.len() as u32);
        let same = |at: u32, side: i32| link_beside(session, at, side).as_ref() == Some(&now);
        let (before, after) = text.split_at(caret as usize);
        let mut start = caret;
        for (at, _) in before.char_indices().rev() {
            if !same(at as u32, 30) {
                break;
            }
            start = at as u32;
        }
        let mut end = caret;
        for (at, letter) in after.char_indices() {
            if !same(caret + at as u32, 30) {
                break;
            }
            end = caret + (at + letter.len_utf8()) as u32;
        }
        let done = wasm_err(
            session
                .doc
                .remove_hyperlink(&session.focus_node, start, end),
        )?;
        session.revision = done.revision().max(session.revision.saturating_add(1));
        dirty.extend(done.dirty_pages());
        if still && !url.is_empty() {
            session.anchor_offset = start;
            session.focus_offset = end;
        }
    }
    if !url.is_empty() {
        let (pages, _) = actions::dispatch_action(session, "setHyperlink", &json!({ "url": url }))?;
        dirty.extend(pages);
        // Writing goes on behind the link, not over it.
        if still {
            session.set_caret(session.focus_node.clone(), session.focus_offset);
        }
    }
    Ok((dirty, Value::Null))
}

/// The names a paragraph's style can be set to.
pub(crate) fn styles(id: &str) -> Result<Value, String> {
    with(id, |session| Ok(json!(session.doc.list_styles())))
}

/// The link under a point on a page counted from 1: an address, or the page a bookmark is on.
pub(crate) fn link_at(id: &str, page: u32, x: i32, y: i32) -> Result<Value, String> {
    with(id, |session| {
        Ok(match session.doc.link_at(page, x, y) {
            Some(link) if link.kind() == "external" => json!({ "url": link.url() }),
            Some(link) => json!({ "page": link.target_page() }),
            None => Value::Null,
        })
    })
}

/// A page counted from 0, `width` pixels wide.
pub(crate) fn draw(id: &str, index: u32, width: u32) -> Result<Vec<u8>, String> {
    with(id, |session| {
        let paper = wasm_err(session.doc.page_size(index))?.width_twip().max(1);
        let dpi = width.clamp(16, 4096) as f32 * 1440.0 / paper as f32;
        let page = wasm_err(session.doc.render_page(index, dpi))?;
        crate::phone::png(page.width_px(), page.height_px(), &page.rgba().0)
    })
}

/// A table too wide for the reading column, whole, so it can be scrolled sideways over its page.
/// `width` is the page's, in pixels, as it is for [`draw`].
pub(crate) fn draw_table(id: &str, index: u32, table: &str, width: u32) -> Result<Vec<u8>, String> {
    with(id, |session| {
        let paper = wasm_err(session.doc.page_size(index))?.width_twip().max(1);
        let dpi = width.clamp(16, 4096) as f32 * 1440.0 / paper as f32;
        let strip = wasm_err(session.doc.render_reflow_table_strip(index, table, dpi))?;
        crate::phone::png(strip.width_px(), strip.height_px(), &strip.rgba().0)
    })
}

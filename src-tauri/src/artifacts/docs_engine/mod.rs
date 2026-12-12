mod actions;
mod extras;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use casual_doc_wasm::{EditResult, WasmDocument};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};
use opendoc::{Document as OpenDocSdk, Format as SdkFormat, SaveMode};
use serde_json::{json, Value};

#[derive(Default, Clone)]
pub(super) struct PendingFormat {
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) underline: Option<bool>,
    pub(super) strike: Option<bool>,
    pub(super) size_half_points: Option<u32>,
    pub(super) color: Option<String>,
    pub(super) highlight: Option<String>,
    pub(super) vert_align: Option<String>,
    pub(super) font: Option<String>,
}

impl PendingFormat {
    pub(super) fn is_empty(&self) -> bool {
        self.bold.is_none()
            && self.italic.is_none()
            && self.underline.is_none()
            && self.strike.is_none()
            && self.size_half_points.is_none()
            && self.color.is_none()
            && self.highlight.is_none()
            && self.vert_align.is_none()
            && self.font.is_none()
    }
}

pub(super) struct PaintedPage {
    dpi: u32,
    width: u32,
    height: u32,
    rows: Vec<u64>,
}

pub(super) struct DocSession {
    pub(super) doc: WasmDocument,
    pub(super) painted: HashMap<u32, PaintedPage>,
    pub(super) anchor_node: String,
    pub(super) anchor_offset: u32,
    pub(super) focus_node: String,
    pub(super) focus_offset: u32,
    pub(super) goal_x: Option<i32>,
    pub(super) pending: PendingFormat,
    pub(super) painter: Option<PendingFormat>,
    pub(super) selected_object: Option<String>,
    pub(super) typing_session: u32,
    pub(super) revision: u32,
}

impl DocSession {
    pub(super) fn is_collapsed(&self) -> bool {
        self.anchor_node == self.focus_node && self.anchor_offset == self.focus_offset
    }

    pub(super) fn set_caret(&mut self, node: String, offset: u32) {
        self.anchor_node = node.clone();
        self.anchor_offset = offset;
        self.focus_node = node;
        self.focus_offset = offset;
        self.pending = PendingFormat::default();
        self.goal_x = None;
    }

    pub(super) fn apply_edit_result(&mut self, res: &EditResult) -> Vec<u32> {
        self.anchor_node = res.anchor_node();
        self.anchor_offset = res.anchor_offset();
        self.focus_node = res.node();
        self.focus_offset = res.offset();
        self.revision = res.revision().max(self.revision.saturating_add(1));
        self.goal_x = None;
        res.dirty_pages()
    }
}

fn sessions() -> &'static Mutex<HashMap<String, DocSession>> {
    static STORE: OnceLock<Mutex<HashMap<String, DocSession>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn wasm_err<T>(res: Result<T, impl std::fmt::Debug>) -> Result<T, String> {
    res.map_err(|_| casual_doc_wasm::take_last_error())
}

pub(super) fn parse_hex_rgb(hex: &str) -> Result<(u8, u8, u8), String> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return Err(format!("Invalid hex color: {hex}"));
    }
    let r = u8::from_str_radix(&clean[0..2], 16).map_err(|_| format!("Invalid color: {hex}"))?;
    let g = u8::from_str_radix(&clean[2..4], 16).map_err(|_| format!("Invalid color: {hex}"))?;
    let b = u8::from_str_radix(&clean[4..6], 16).map_err(|_| format!("Invalid color: {hex}"))?;
    Ok((r, g, b))
}

fn create_blank_docx_bytes() -> Result<Vec<u8>, String> {
    let doc = OpenDocSdk::create().map_err(|e| e.to_string())?;
    let (bytes, _) = doc
        .save(SdkFormat::Docx, SaveMode::Semantic)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn parse_json_or_empty(raw: &str, fallback: Value) -> Value {
    serde_json::from_str(raw).unwrap_or(fallback)
}

fn snapshot_of(session: &DocSession) -> Value {
    let doc = &session.doc;
    let page_count = doc.page_count();
    let mut page_sizes = Vec::with_capacity(page_count as usize);
    for idx in 0..page_count {
        if let Ok(sz) = doc.page_size(idx) {
            page_sizes.push(json!({
                "widthTwip": sz.width_twip(),
                "heightTwip": sz.height_twip(),
            }));
        }
    }

    let caret_rect_raw = doc.caret_rect(&session.focus_node, session.focus_offset);
    let caret_page = if caret_rect_raw.len() >= 5 {
        (caret_rect_raw[0].max(1) - 1) as u32
    } else {
        0
    };
    let caret_rect = if caret_rect_raw.len() >= 5 {
        json!({
            "page": caret_rect_raw[0],
            "x": caret_rect_raw[1],
            "y": caret_rect_raw[2],
            "w": caret_rect_raw[3],
            "h": caret_rect_raw[4],
        })
    } else {
        Value::Null
    };

    let sel_rects_raw = if session.is_collapsed() {
        Vec::new()
    } else {
        doc.selection_rects(
            &session.anchor_node,
            session.anchor_offset,
            &session.focus_node,
            session.focus_offset,
        )
    };
    let mut selection_rects = Vec::new();
    for chunk in sel_rects_raw.chunks_exact(5) {
        selection_rects.push(json!({
            "page": chunk[0],
            "x": chunk[1],
            "y": chunk[2],
            "w": chunk[3],
            "h": chunk[4],
        }));
    }

    let ruler_geom = doc.page_ruler_geometry(caret_page).ok();
    let indents = doc.paragraph_indent(&session.focus_node);
    let ruler = json!({
        "widthTwip": ruler_geom.map_or(12240, |r| r.width_twip()),
        "marginStartTwip": ruler_geom.map_or(1440, |r| r.margin_start_twip()),
        "marginEndTwip": ruler_geom.map_or(1440, |r| r.margin_end_twip()),
        "startTwip": indents.start_twip(),
        "endTwip": indents.end_twip(),
        "firstLineTwip": indents.first_line_twip(),
        "hangingTwip": indents.hanging_twip(),
    });

    let fmt = if session.is_collapsed() {
        doc.caret_format(&session.focus_node, session.focus_offset)
    } else {
        doc.selection_format(
            &session.anchor_node,
            session.anchor_offset,
            &session.focus_node,
            session.focus_offset,
        )
    };
    let run_style = if session.is_collapsed() {
        doc.caret_run_style(&session.focus_node, session.focus_offset)
    } else {
        doc.selection_run_style(
            &session.anchor_node,
            session.anchor_offset,
            &session.focus_node,
            session.focus_offset,
        )
    };

    let effective_size = session
        .pending
        .size_half_points
        .map(|hp| hp as f32 / 2.0)
        .unwrap_or_else(|| {
            let pts = run_style.size_points();
            if pts > 0.0 { pts } else { 11.0 }
        });
    let effective_font = session
        .pending
        .font
        .clone()
        .unwrap_or_else(|| {
            let f = run_style.font();
            if f.is_empty() { "Arial".to_string() } else { f }
        });
    let effective_color = session
        .pending
        .color
        .clone()
        .unwrap_or_else(|| run_style.color());
    let effective_highlight = session
        .pending
        .highlight
        .clone()
        .unwrap_or_else(|| run_style.highlight());
    let vert = session.pending.vert_align.as_deref();
    let superscript = vert.map_or(run_style.superscript(), |v| v == "super");
    let subscript = vert.map_or(run_style.subscript(), |v| v == "sub");

    let stats = doc.document_stats();
    let outline: Vec<Value> = doc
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

    let style_name = doc.paragraph_style_at(&session.focus_node);
    let alignment = doc.alignment_at(&session.focus_node, session.focus_offset);
    let list_style = doc.list_style_at(&session.focus_node);

    let table_info = doc.table_info(&session.focus_node);
    let in_table = table_info.found();
    let tabs_raw = doc.paragraph_tabs(&session.focus_node);
    let mut tab_stops = Vec::new();
    for pair in tabs_raw.chunks_exact(2) {
        tab_stops.push(json!({ "positionTwips": pair[0], "alignCode": pair[1] }));
    }
    let selected_object = session.selected_object.as_ref().and_then(|obj_id| {
        let rect = doc.object_rect(obj_id);
        if rect.len() >= 5 {
            Some(json!({
                "id": obj_id,
                "wrap": doc.object_wrap(obj_id),
                "rect": {
                    "page": rect[0],
                    "x": rect[1],
                    "y": rect[2],
                    "w": rect[3],
                    "h": rect[4],
                }
            }))
        } else {
            None
        }
    });

    json!({
        "pageCount": page_count,
        "inTable": in_table,
        "tableStyles": if in_table { doc.list_table_styles() } else { Vec::new() },
        "painterActive": session.painter.is_some(),
        "tabStops": tab_stops,
        "selectedObject": selected_object,
        "pageSizes": page_sizes,
        "ruler": ruler,
        "caret": {
            "node": session.focus_node,
            "offset": session.focus_offset,
            "rect": caret_rect,
        },
        "anchor": {
            "node": session.anchor_node,
            "offset": session.anchor_offset,
        },
        "collapsed": session.is_collapsed(),
        "selectionRects": selection_rects,
        "format": {
            "bold": session.pending.bold.unwrap_or_else(|| fmt.bold()),
            "italic": session.pending.italic.unwrap_or_else(|| fmt.italic()),
            "underline": session.pending.underline.unwrap_or_else(|| fmt.underline()),
            "strike": session.pending.strike.unwrap_or_else(|| fmt.strike()),
            "font": effective_font,
            "fontMixed": run_style.font_mixed(),
            "sizePoints": effective_size,
            "sizeMixed": run_style.size_mixed(),
            "color": effective_color,
            "colorMixed": run_style.color_mixed(),
            "highlight": effective_highlight,
            "highlightMixed": run_style.highlight_mixed(),
            "superscript": superscript,
            "subscript": subscript,
            "alignment": alignment,
            "style": if style_name.is_empty() { "Normal".to_string() } else { style_name },
            "listStyle": list_style,
        },
        "stats": {
            "words": stats.words(),
            "characters": stats.characters(),
            "charactersWithSpaces": stats.characters_with_spaces(),
            "paragraphs": stats.paragraphs(),
            "pages": stats.pages().max(page_count),
        },
        "canUndo": doc.can_undo(),
        "canRedo": doc.can_redo(),
        "trackChanges": doc.track_revisions(),
        "formattingMarks": parse_json_or_empty(&doc.formatting_marks(), json!({ "any": false })),
        "pageSetup": parse_json_or_empty(&doc.page_setup(), json!({})),
        "outline": outline,
        "comments": parse_json_or_empty(&doc.list_comments(), json!([])),
        "revisions": parse_json_or_empty(&doc.list_revisions(), json!([])),
        "properties": parse_json_or_empty(&doc.document_properties(), json!({})),
        "styles": doc.list_styles(),
        "revision": session.revision,
    })
}

pub(super) fn transform_case(text: &str, mode: &str) -> String {
    match mode {
        "upper" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "title" => text
            .split_inclusive(char::is_whitespace)
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => {
                        let mut out = first.to_uppercase().to_string();
                        out.push_str(&chars.as_str().to_lowercase());
                        out
                    }
                    None => String::new(),
                }
            })
            .collect(),
        "sentence" => {
            let mut out = String::with_capacity(text.len());
            let mut cap_next = true;
            for ch in text.chars() {
                if cap_next && ch.is_alphabetic() {
                    out.extend(ch.to_uppercase());
                    cap_next = false;
                } else {
                    out.extend(ch.to_lowercase());
                    if matches!(ch, '.' | '!' | '?') {
                        cap_next = true;
                    }
                }
            }
            out
        }
        "toggle" => text
            .chars()
            .flat_map(|ch| {
                if ch.is_uppercase() {
                    ch.to_lowercase().collect::<Vec<_>>()
                } else {
                    ch.to_uppercase().collect::<Vec<_>>()
                }
            })
            .collect(),
        _ => text.to_string(),
    }
}

fn docs_open_blocking(bytes: Option<Vec<u8>>, author: Option<String>) -> Result<Value, String> {
    let raw = match bytes {
        Some(b) if !b.is_empty() => b,
        _ => create_blank_docx_bytes()?,
    };
    let mut doc = wasm_err(casual_doc_wasm::open(&raw))?;
    if let Some(name) = author.filter(|s| !s.trim().is_empty()) {
        let _ = doc.set_active_author(&name, None, None);
    }
    let first = doc.first_position();
    let session = DocSession {
        doc,
        painted: HashMap::new(),
        anchor_node: first.node(),
        anchor_offset: first.offset(),
        focus_node: first.node(),
        focus_offset: first.offset(),
        goal_x: None,
        pending: PendingFormat::default(),
        painter: None,
        selected_object: None,
        typing_session: 1,
        revision: 0,
    };
    let snap = snapshot_of(&session);
    let session_id = format!("doc_{}", uuid::Uuid::new_v4().simple());
    sessions()
        .lock()
        .map_err(|_| "Docs engine is busy.")?
        .insert(session_id.clone(), session);
    Ok(json!({ "sessionId": session_id, "snapshot": snap }))
}

fn docs_close_blocking(session_id: String) -> Result<(), String> {
    sessions()
        .lock()
        .map_err(|_| "Docs engine is busy.")?
        .remove(&session_id);
    Ok(())
}

fn docs_snapshot_blocking(session_id: String) -> Result<Value, String> {
    let guard = sessions().lock().map_err(|_| "Docs engine is busy.")?;
    let session = guard
        .get(&session_id)
        .ok_or_else(|| "Document session not found.".to_string())?;
    Ok(snapshot_of(session))
}

fn row_hashes(rgba: &[u8], width: u32) -> Vec<u64> {
    let stride = width as usize * 4;
    rgba.chunks_exact(stride)
        .map(|row| {
            let mut hash = 0xcbf2_9ce4_8422_2325_u64;
            let words = row.chunks_exact(8);
            let tail = words.remainder();
            for word in words {
                let value = u64::from_le_bytes(word.try_into().unwrap_or([0; 8]));
                hash = (hash ^ value).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(29);
            }
            for byte in tail {
                hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
            hash
        })
        .collect()
}

fn docs_render_page_blocking(
    session_id: String,
    page: u32,
    dpi: Option<f32>,
    base: bool,
) -> Result<Vec<u8>, String> {
    let mut guard = sessions().lock().map_err(|_| "Docs engine is busy.")?;
    let session = guard
        .get_mut(&session_id)
        .ok_or_else(|| "Document session not found.".to_string())?;
    let dpi = dpi.unwrap_or(144.0).clamp(72.0, 288.0);
    let bitmap = wasm_err(session.doc.render_page(page, dpi))?;
    let width = bitmap.width_px();
    let height = bitmap.height_px();
    let rgba = bitmap.rgba().0;
    let rows = row_hashes(&rgba, width);
    let dpi_key = dpi.round() as u32;
    let previous = session
        .painted
        .get(&page)
        .filter(|painted| base && painted.dpi == dpi_key && painted.width == width && painted.height == height);
    let (top, bottom) = match previous {
        Some(painted) => {
            let first = rows.iter().zip(&painted.rows).position(|(a, b)| a != b);
            match first {
                Some(first) => {
                    let last = rows.iter().zip(&painted.rows).rposition(|(a, b)| a != b).unwrap_or(first);
                    (first as u32, last as u32 + 1)
                }
                None => (0, 0),
            }
        }
        None => (0, height),
    };
    session.painted.insert(page, PaintedPage { dpi: dpi_key, width, height, rows });
    let mut out = Vec::with_capacity(24);
    for value in [width, height, 0, top, if bottom > top { width } else { 0 }, bottom - top] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    if bottom > top {
        let stride = width as usize * 4;
        let band = &rgba[top as usize * stride..bottom as usize * stride];
        let encoder = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Up);
        encoder
            .write_image(band, width, bottom - top, ExtendedColorType::Rgba8)
            .map_err(|e| format!("Failed to encode page image: {e}"))?;
    }
    Ok(out)
}

fn docs_action_blocking(
    session_id: String,
    action: String,
    payload: Option<Value>,
) -> Result<Value, String> {
    let payload = payload.unwrap_or_else(|| json!({}));
    let mut guard = sessions().lock().map_err(|_| "Docs engine is busy.")?;
    let session = guard
        .get_mut(&session_id)
        .ok_or_else(|| "Document session not found.".to_string())?;
    let (mut dirty_pages, extra) = actions::dispatch_action(session, &action, &payload)?;
    dirty_pages.sort_unstable();
    dirty_pages.dedup();
    Ok(json!({
        "snapshot": snapshot_of(session),
        "dirtyPages": dirty_pages,
        "extra": extra,
    }))
}

fn docs_undo_blocking(session_id: String) -> Result<Value, String> {
    let mut guard = sessions().lock().map_err(|_| "Docs engine is busy.")?;
    let session = guard
        .get_mut(&session_id)
        .ok_or_else(|| "Document session not found.".to_string())?;
    let mut dirty_pages = Vec::new();
    if session.doc.can_undo() {
        let res = wasm_err(session.doc.undo())?;
        dirty_pages = session.apply_edit_result(&res);
    }
    Ok(json!({ "snapshot": snapshot_of(session), "dirtyPages": dirty_pages }))
}

fn docs_redo_blocking(session_id: String) -> Result<Value, String> {
    let mut guard = sessions().lock().map_err(|_| "Docs engine is busy.")?;
    let session = guard
        .get_mut(&session_id)
        .ok_or_else(|| "Document session not found.".to_string())?;
    let mut dirty_pages = Vec::new();
    if session.doc.can_redo() {
        let res = wasm_err(session.doc.redo())?;
        dirty_pages = session.apply_edit_result(&res);
    }
    Ok(json!({ "snapshot": snapshot_of(session), "dirtyPages": dirty_pages }))
}

fn docs_export_blocking(session_id: String, format: String) -> Result<Vec<u8>, String> {
    let mut guard = sessions().lock().map_err(|_| "Docs engine is busy.")?;
    let session = guard
        .get_mut(&session_id)
        .ok_or_else(|| "Document session not found.".to_string())?;
    let lower = format.to_ascii_lowercase();
    if lower == "docx" {
        return wasm_err(session.doc.export_docx());
    }
    let format_id = match lower.as_str() {
        "pdf" => "pdf",
        "odt" => "odt",
        "rtf" => "rtf",
        "html" | "htm" => "html",
        "md" | "markdown" => "markdown",
        "txt" | "text" => "txt",
        other => return Err(format!("Unsupported export format: {other}")),
    };
    let artifact = wasm_err(session.doc.export_as(format_id, "semantic"))?;
    Ok(artifact.bytes())
}

async fn off_main<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|_| "Docs engine stopped.".to_string())?
}

#[tauri::command]
pub(crate) async fn docs_open(bytes: Option<Vec<u8>>, author: Option<String>) -> Result<Value, String> {
    off_main(move || docs_open_blocking(bytes, author)).await
}

#[tauri::command]
pub(crate) async fn docs_close(session_id: String) -> Result<(), String> {
    off_main(move || docs_close_blocking(session_id)).await
}

#[tauri::command]
pub(crate) async fn docs_snapshot(session_id: String) -> Result<Value, String> {
    off_main(move || docs_snapshot_blocking(session_id)).await
}

#[tauri::command]
pub(crate) async fn docs_render_page(
    session_id: String,
    page: u32,
    dpi: Option<f32>,
    base: Option<bool>,
) -> Result<tauri::ipc::Response, String> {
    let png = off_main(move || docs_render_page_blocking(session_id, page, dpi, base.unwrap_or(false))).await?;
    Ok(tauri::ipc::Response::new(png))
}

#[tauri::command]
pub(crate) async fn docs_action(
    session_id: String,
    action: String,
    payload: Option<Value>,
) -> Result<Value, String> {
    off_main(move || docs_action_blocking(session_id, action, payload)).await
}

#[tauri::command]
pub(crate) async fn docs_undo(session_id: String) -> Result<Value, String> {
    off_main(move || docs_undo_blocking(session_id)).await
}

#[tauri::command]
pub(crate) async fn docs_redo(session_id: String) -> Result<Value, String> {
    off_main(move || docs_redo_blocking(session_id)).await
}

#[tauri::command]
pub(crate) async fn docs_export(
    session_id: String,
    format: String,
) -> Result<tauri::ipc::Response, String> {
    let bytes = off_main(move || docs_export_blocking(session_id, format)).await?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_wasm_document_edits_renders_and_exports() {
        let opened = docs_open_blocking(None, Some("Tester".into())).expect("open blank");
        let sid = opened["sessionId"].as_str().expect("sessionId").to_string();
        assert_eq!(opened["snapshot"]["pageCount"].as_u64(), Some(1));
        assert!(opened["snapshot"]["caret"]["rect"].is_object());

        let typed = docs_action_blocking(
            sid.clone(),
            "insertText".into(),
            Some(json!({ "text": "Hello Misty Docs" })),
        )
        .expect("type text");
        assert_eq!(typed["snapshot"]["stats"]["words"].as_u64(), Some(3));

        let bytes = docs_export_blocking(sid.clone(), "docx".into()).expect("export docx");
        assert!(bytes.starts_with(b"PK"), "docx should be a zip archive");

        docs_close_blocking(sid).expect("close");
    }
}

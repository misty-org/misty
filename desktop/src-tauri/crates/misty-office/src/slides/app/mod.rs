//! Misty Slides session manager.
//!
//! All slide and shape coordinates (`x`, `y`, `cx`, `cy`) use OOXML English
//! Metric Units (EMU), where **1 inch = 914,400 EMU** (`EMU_PER_INCH`).
//! Standard 16:9 widescreen slides are `12,192,000 × 6,858,000` EMU (13.333 × 7.5 in).
//!
//! Supported basic `insert_shape` kinds (`SUPPORTED_SHAPE_KINDS`):
//! `textbox`, `rectangle`, `oval`, `line`, `arrow` (plus preset geometries via
//! `insert_preset`, tables via `insert_table`, and charts via `insert_chart`).

mod actions;
mod design_actions;
#[cfg(feature = "phone")]
pub(crate) mod phone;
mod read;
mod snapshot;
mod text_actions;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::slides::wasm::{Clip, SlideClip, Viewer};
use serde_json::{Value, json};

/// OOXML English Metric Units per inch (`914,400` EMU = 1 inch).
pub const EMU_PER_INCH: i64 = 914_400;

/// Supported basic shape kinds for `insert_shape`.
pub const SUPPORTED_SHAPE_KINDS: &[&str] = &["textbox", "rectangle", "oval", "line", "arrow"];

pub(super) struct SlideSession {
    pub(super) viewer: Viewer,
    pub(super) active_slide: usize,
    pub(super) revision: u32,
    pub(super) author: Option<String>,
    pub(super) shape_clip: Option<Clip>,
    pub(super) slide_clip: Option<SlideClip>,
}

fn sessions() -> &'static Mutex<HashMap<String, SlideSession>> {
    static STORE: OnceLock<Mutex<HashMap<String, SlideSession>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn open_viewer(bytes: Option<Vec<u8>>, theme: Option<u32>) -> Result<Viewer, String> {
    match bytes {
        Some(raw) if !raw.is_empty() => Viewer::open(raw).map_err(|e| e.to_string()),
        _ => match theme {
            Some(idx) => Viewer::template(idx as usize).map_err(|e| e.to_string()),
            None => Viewer::blank().map_err(|e| e.to_string()),
        },
    }
}

pub fn open(
    bytes: Option<Vec<u8>>,
    author: Option<String>,
    theme: Option<u32>,
) -> Result<Value, String> {
    let viewer = open_viewer(bytes, theme)?;
    let id = uuid::Uuid::new_v4().to_string();
    let session = SlideSession {
        viewer,
        active_slide: 0,
        revision: 1,
        author,
        shape_clip: None,
        slide_clip: None,
    };
    let snap = snapshot::build_snapshot(&session)?;
    sessions()
        .lock()
        .map_err(|_| "Slides session store poisoned".to_string())?
        .insert(id.clone(), session);
    Ok(json!({
        "sessionId": id,
        "snapshot": snap,
    }))
}

pub fn close(session_id: String) -> Result<(), String> {
    if let Ok(mut guard) = sessions().lock() {
        guard.remove(&session_id);
    }
    Ok(())
}

fn with_session<T>(
    session_id: &str,
    job: impl FnOnce(&mut SlideSession) -> Result<T, String>,
) -> Result<T, String> {
    let mut guard = sessions()
        .lock()
        .map_err(|_| "Slides session store poisoned".to_string())?;
    let state = guard
        .get_mut(session_id)
        .ok_or_else(|| "Slides session not found".to_string())?;
    job(state)
}

pub fn snapshot(session_id: String, slide: Option<u32>) -> Result<Value, String> {
    with_session(&session_id, |state| {
        if let Some(idx) = slide {
            let count = state.viewer.slide_count();
            if count > 0 {
                state.active_slide = (idx as usize).min(count - 1);
            }
        }
        snapshot::build_snapshot(state)
    })
}

pub fn read(session_id: String, slide: Option<u32>) -> Result<Value, String> {
    with_session(&session_id, |state| {
        read::read_slides(state, slide.map(|s| s as usize))
    })
}

/// Applies multiple Slides actions atomically; rolls back all changes if any step fails.
pub fn apply_batch(session_id: String, ops: Vec<Value>) -> Result<Value, String> {
    with_session(&session_id, |state| {
        let (result, mutated) = read::apply_batch_atomic(state, &ops)?;
        if mutated {
            state.revision = state.revision.wrapping_add(1);
        }
        let count = state.viewer.slide_count();
        if count > 0 && state.active_slide >= count {
            state.active_slide = count - 1;
        }
        let snap = snapshot::build_snapshot(state)?;
        let changed_count = result["count"].as_u64().unwrap_or(0) as usize;
        let ids = result["ids"].clone();
        Ok(json!({
            "snapshot": snap,
            "result": result,
            "mutated": mutated,
            "changed": mutated,
            "count": changed_count,
            "ids": ids,
        }))
    })
}

pub fn action(session_id: String, action: Value) -> Result<Value, String> {
    with_session(&session_id, |state| {
        let (result, mutated) = actions::apply_action(state, &action)?;
        if mutated {
            state.revision = state.revision.wrapping_add(1);
        }
        let count = state.viewer.slide_count();
        if count > 0 && state.active_slide >= count {
            state.active_slide = count - 1;
        }
        let mut ids = Vec::new();
        read::collect_created_ids(&result, &mut ids);
        let changed_count = result
            .get("count")
            .or_else(|| result.get("deleted"))
            .or_else(|| result.get("pasted"))
            .and_then(Value::as_u64)
            .unwrap_or(u64::from(mutated)) as usize;
        let snap = snapshot::build_snapshot(state)?;
        Ok(json!({
            "snapshot": snap,
            "result": result,
            "mutated": mutated,
            "changed": mutated,
            "count": changed_count,
            "ids": ids,
        }))
    })
}

/// Shows the slide an undo or redo changed, and says whether there was one.
fn after_history(state: &mut SlideSession, changed: Option<usize>) -> Result<Value, String> {
    if let Some(slide_idx) = changed {
        state.active_slide = slide_idx.min(state.viewer.slide_count().saturating_sub(1));
        state.revision = state.revision.wrapping_add(1);
    }
    let snap = snapshot::build_snapshot(state)?;
    Ok(json!({
        "snapshot": snap,
        "changed": changed.is_some(),
    }))
}

pub fn undo(session_id: String) -> Result<Value, String> {
    with_session(&session_id, |state| {
        let changed = state.viewer.undo().map_err(|e| e.to_string())?;
        after_history(state, changed)
    })
}

pub fn redo(session_id: String) -> Result<Value, String> {
    with_session(&session_id, |state| {
        let changed = state.viewer.redo().map_err(|e| e.to_string())?;
        after_history(state, changed)
    })
}

pub fn export(
    session_id: String,
    format: String,
    slide: Option<u32>,
    width: Option<u32>,
) -> Result<Vec<u8>, String> {
    with_session(&session_id, |state| {
        match format.to_ascii_lowercase().as_str() {
            "pptx" => state.viewer.save().map_err(|e| e.to_string()),
            "ppsx" | "potx" => state
                .viewer
                .save_as(&format, false)
                .map_err(|e| e.to_string()),
            "pdf" => state.viewer.export_pdf().map_err(|e| e.to_string()),
            "png" => {
                let idx = slide.map(|s| s as usize).unwrap_or(state.active_slide);
                let w = width.unwrap_or(1920).clamp(64, 3840);
                state.viewer.render_png(idx, w).map_err(|e| e.to_string())
            }
            other => Err(format!("Unsupported Slides export format: {other}")),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_deck_round_trips_and_renders() {
        let opened = open(None, Some("Tester".to_string()), None).expect("open blank deck");
        let session_id = opened["sessionId"].as_str().expect("sessionId").to_string();
        assert_eq!(opened["snapshot"]["slideCount"].as_u64(), Some(1));

        let mut guard = sessions().lock().unwrap();
        let state = guard.get_mut(&session_id).unwrap();

        // Add a second slide and insert a shape
        let (_, mutated) = actions::apply_action(state, &json!({ "type": "new_slide", "at": 1 }))
            .expect("new slide");
        assert!(mutated);
        assert_eq!(state.viewer.slide_count(), 2);

        let (_, mutated) = actions::apply_action(
            state,
            &json!({
                "type": "insert_shape",
                "kind": "rectangle",
                "x": 914400,
                "y": 914400,
                "cx": 2743200,
                "cy": 1371600
            }),
        )
        .expect("insert shape");
        assert!(mutated);

        // Render PNG
        let png = state.viewer.render_png(1, 640).expect("render png");
        assert!(png.len() > 100);
        assert_eq!(&png[0..4], b"\x89PNG");

        // Save PPTX and re-open
        let pptx = state.viewer.save().expect("save pptx");
        assert!(pptx.len() > 1000);
        let reopened = Viewer::open(pptx).expect("reopen pptx");
        assert_eq!(reopened.slide_count(), 2);

        guard.remove(&session_id);
    }

    #[test]
    fn slides_read_returns_text_tables_charts_and_batch_rolls_back_atomically() {
        let opened = open(None, Some("Tester".to_string()), None).unwrap();
        let sid = opened["sessionId"].as_str().unwrap().to_string();

        // Insert a textbox with text, a table with cell text, and a chart.
        let tb = action(
            sid.clone(),
            json!({
                "type": "insert_shape",
                "kind": "textbox",
                "x": EMU_PER_INCH,
                "y": EMU_PER_INCH,
                "cx": EMU_PER_INCH * 4,
                "cy": EMU_PER_INCH
            }),
        )
        .unwrap();
        let tb_node = tb["ids"][0].as_u64().unwrap() as u32;
        let part = tb["snapshot"]["activePart"].as_u64().unwrap() as u32;
        action(
            sid.clone(),
            json!({
                "type": "text_replace_all",
                "part": part,
                "node": tb_node,
                "text": "Quarterly Results"
            }),
        )
        .unwrap();

        let tbl = action(
            sid.clone(),
            json!({ "type": "insert_table", "rows": 2, "cols": 2 }),
        )
        .unwrap();
        let tbl_node = tbl["ids"][0].as_u64().unwrap() as u32;
        action(
            sid.clone(),
            json!({
                "type": "set_table_cell_text",
                "node": tbl_node,
                "row": 0,
                "col": 1,
                "text": "Q4 Revenue"
            }),
        )
        .unwrap();

        let ch = action(
            sid.clone(),
            json!({ "type": "insert_chart", "kind": "column" }),
        )
        .unwrap();
        assert_eq!(ch["changed"], true);
        assert_eq!(ch["ids"].as_array().unwrap().len(), 1);

        // `read` returns shape text, table cells, chart data, EMU metadata, and shape kinds.
        let data = read(sid.clone(), Some(0)).unwrap();
        assert_eq!(data["slideSize"]["emuPerInch"], EMU_PER_INCH);
        let shapes = data["slides"][0]["shapes"].as_array().unwrap();
        assert!(
            shapes
                .iter()
                .any(|s| s["text"].as_str() == Some("Quarterly Results"))
        );
        assert!(
            shapes
                .iter()
                .any(|s| s["table"]["cells"][0][1].as_str() == Some("Q4 Revenue"))
        );
        assert!(shapes.iter().any(|s| s["chart"]["series"].is_array()));

        // Multi-step batch that succeeds in step 0 & step 1 but fails in step 2 MUST roll back
        // completely (slideCount stays 1 and no extra shape remains!).
        let shape_count_before = shapes.len();
        let err = apply_batch(
            sid.clone(),
            vec![
                json!({ "type": "new_slide", "at": 1 }),
                json!({ "type": "insert_shape", "kind": "rectangle" }),
                json!({ "type": "insert_shape", "kind": "nonexistent_shape_kind" }),
            ],
        );
        assert!(err.is_err());

        let after_rollback = read(sid.clone(), None).unwrap();
        assert_eq!(after_rollback["slideCount"], 1);
        assert_eq!(
            after_rollback["slides"][0]["shapes"]
                .as_array()
                .unwrap()
                .len(),
            shape_count_before
        );

        close(sid).unwrap();
    }
}

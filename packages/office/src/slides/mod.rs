mod actions;
mod design_actions;
#[cfg(feature = "phone")]
pub(crate) mod phone;
mod snapshot;
mod text_actions;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use misty_slides_wasm::{Clip, SlideClip, Viewer};
use serde_json::{json, Value};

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
        let snap = snapshot::build_snapshot(state)?;
        Ok(json!({
            "snapshot": snap,
            "result": result,
            "mutated": mutated,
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
}

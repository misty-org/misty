//! Per-engine Docs, Sheets, and Slides headless runners for `headless_office`.

use misty_office::{docs, sheets, slides};
use serde_json::{json, Value};

use super::{OfficeKind, OfficeWorkerError, StoredArtifact, TypedDocOp, TypedSheetOp};

pub(super) struct ExecOutcome {
    pub changed: bool,
    pub data: Value,
    pub updated_bytes: Option<Vec<u8>>,
    pub binary_output: Option<Vec<u8>>,
    pub mime_type: Option<String>,
}

struct SessionCleanup {
    kind: OfficeKind,
    session_id: String,
}

impl Drop for SessionCleanup {
    fn drop(&mut self) {
        let id = self.session_id.clone();
        match self.kind {
            OfficeKind::Docs => {
                let _ = docs::close(id);
            }
            OfficeKind::Sheets => {
                let _ = sheets::close(id);
            }
            OfficeKind::Slides => {
                let _ = slides::close(id);
            }
        }
    }
}

fn open_docs_session(
    artifact: &StoredArtifact,
    author: Option<String>,
) -> Result<(String, SessionCleanup), OfficeWorkerError> {
    let opened = docs::open(Some(artifact.bytes.clone()), author).map_err(|e| {
        OfficeWorkerError::EngineFailure {
            message: format!("Could not open Docs artifact `{}`: {e}", artifact.filename),
        }
    })?;
    let sid = opened["sessionId"]
        .as_str()
        .ok_or_else(|| OfficeWorkerError::EngineFailure {
            message: "Docs engine did not return a sessionId.".to_owned(),
        })?
        .to_owned();
    let cleanup = SessionCleanup {
        kind: OfficeKind::Docs,
        session_id: sid.clone(),
    };
    Ok((sid, cleanup))
}

pub(super) fn run_docs_read(
    artifact: &StoredArtifact,
    author: Option<String>,
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_docs_session(artifact, author)?;
    let data = docs::read(sid).map_err(|e| OfficeWorkerError::EngineFailure { message: e })?;
    Ok(ExecOutcome {
        changed: false,
        data,
        updated_bytes: None,
        binary_output: None,
        mime_type: None,
    })
}

pub(super) fn run_docs_find(
    artifact: &StoredArtifact,
    author: Option<String>,
    query: &str,
    match_case: bool,
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_docs_session(artifact, author)?;
    let res = docs::action(
        sid,
        "find".to_owned(),
        Some(json!({ "query": query, "matchCase": match_case })),
    )
    .map_err(|e| OfficeWorkerError::InvalidRequest { message: e })?;
    Ok(ExecOutcome {
        changed: false,
        data: res["extra"].clone(),
        updated_bytes: None,
        binary_output: None,
        mime_type: None,
    })
}

pub(super) fn run_docs_edit(
    artifact: &StoredArtifact,
    author: Option<String>,
    ops: &[TypedDocOp],
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_docs_session(artifact, author)?;
    let mut any_changed = false;
    let mut total_count = 0usize;
    let mut all_ids: Vec<Value> = Vec::new();
    for (idx, op) in ops.iter().enumerate() {
        let res = docs::action(sid.clone(), op.action.clone(), Some(op.payload.clone())).map_err(
            |e| OfficeWorkerError::InvalidRequest {
                message: format!("Docs edit failed at step {idx} (`{}`): {e}", op.action),
            },
        )?;
        if res["changed"].as_bool().unwrap_or(false) {
            any_changed = true;
            total_count += res["count"].as_u64().unwrap_or(1) as usize;
        }
        if let Some(ids) = res["ids"].as_array() {
            all_ids.extend(ids.iter().cloned());
        }
    }
    let updated_bytes = if any_changed {
        Some(
            docs::export(sid, "docx".to_owned())
                .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?,
        )
    } else {
        None
    };
    Ok(ExecOutcome {
        changed: any_changed,
        data: json!({ "changed": any_changed, "count": total_count, "ids": all_ids }),
        updated_bytes,
        binary_output: None,
        mime_type: None,
    })
}

pub(super) fn run_docs_render(
    artifact: &StoredArtifact,
    author: Option<String>,
    page_index: u32,
    width_px: Option<u32>,
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_docs_session(artifact, author)?;
    let png = docs::render_page_png(sid, page_index, width_px)
        .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?;
    Ok(ExecOutcome {
        changed: false,
        data: json!({ "pageIndex": page_index, "bytes": png.len() }),
        updated_bytes: None,
        binary_output: Some(png),
        mime_type: Some("image/png".to_owned()),
    })
}

pub(super) fn run_docs_export(
    artifact: &StoredArtifact,
    author: Option<String>,
    format: &str,
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_docs_session(artifact, author)?;
    let bytes = docs::export(sid, format.to_owned())
        .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?;
    Ok(ExecOutcome {
        changed: false,
        data: json!({ "format": format, "bytes": bytes.len() }),
        updated_bytes: None,
        binary_output: Some(bytes),
        mime_type: Some("application/octet-stream".to_owned()),
    })
}

fn open_sheets_session(
    artifact: &StoredArtifact,
    author: Option<String>,
) -> Result<(String, SessionCleanup), OfficeWorkerError> {
    let opened = sheets::open(
        Some(artifact.bytes.clone()),
        Some(artifact.filename.clone()),
        author,
    )
    .map_err(|e| OfficeWorkerError::EngineFailure {
        message: format!(
            "Could not open Sheets artifact `{}`: {e}",
            artifact.filename
        ),
    })?;
    let sid = opened["sessionId"]
        .as_str()
        .ok_or_else(|| OfficeWorkerError::EngineFailure {
            message: "Sheets engine did not return a sessionId.".to_owned(),
        })?
        .to_owned();
    let cleanup = SessionCleanup {
        kind: OfficeKind::Sheets,
        session_id: sid.clone(),
    };
    Ok((sid, cleanup))
}

pub(super) fn run_sheets_read(
    artifact: &StoredArtifact,
    author: Option<String>,
    sheet: Option<Value>,
    range: Option<String>,
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_sheets_session(artifact, author)?;
    let data = sheets::read(sid, sheet, range)
        .map_err(|e| OfficeWorkerError::InvalidRequest { message: e })?;
    Ok(ExecOutcome {
        changed: false,
        data,
        updated_bytes: None,
        binary_output: None,
        mime_type: None,
    })
}

pub(super) fn run_sheets_edit(
    artifact: &StoredArtifact,
    author: Option<String>,
    ops: &[TypedSheetOp],
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_sheets_session(artifact, author)?;
    let mut any_changed = false;
    let mut total_count = 0usize;
    let mut all_ids: Vec<Value> = Vec::new();
    for (idx, op) in ops.iter().enumerate() {
        let res =
            sheets::action(sid.clone(), op.action.clone(), op.payload.clone()).map_err(|e| {
                OfficeWorkerError::InvalidRequest {
                    message: format!("Sheets edit failed at step {idx} (`{}`): {e}", op.action),
                }
            })?;
        if res["changed"].as_bool().unwrap_or(false) {
            any_changed = true;
            total_count += res["count"].as_u64().unwrap_or(1) as usize;
        }
        if let Some(ids) = res["ids"].as_array() {
            all_ids.extend(ids.iter().cloned());
        }
    }
    let updated_bytes = if any_changed {
        Some(
            sheets::export(sid, "xlsx".to_owned())
                .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?,
        )
    } else {
        None
    };
    Ok(ExecOutcome {
        changed: any_changed,
        data: json!({ "changed": any_changed, "count": total_count, "ids": all_ids }),
        updated_bytes,
        binary_output: None,
        mime_type: None,
    })
}

pub(super) fn run_sheets_export(
    artifact: &StoredArtifact,
    author: Option<String>,
    format: &str,
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_sheets_session(artifact, author)?;
    let bytes = sheets::export(sid, format.to_owned())
        .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?;
    Ok(ExecOutcome {
        changed: false,
        data: json!({ "format": format, "bytes": bytes.len() }),
        updated_bytes: None,
        binary_output: Some(bytes),
        mime_type: Some("application/octet-stream".to_owned()),
    })
}

fn open_slides_session(
    artifact: &StoredArtifact,
    author: Option<String>,
) -> Result<(String, SessionCleanup), OfficeWorkerError> {
    let opened = slides::open(Some(artifact.bytes.clone()), author, None).map_err(|e| {
        OfficeWorkerError::EngineFailure {
            message: format!(
                "Could not open Slides artifact `{}`: {e}",
                artifact.filename
            ),
        }
    })?;
    let sid = opened["sessionId"]
        .as_str()
        .ok_or_else(|| OfficeWorkerError::EngineFailure {
            message: "Slides engine did not return a sessionId.".to_owned(),
        })?
        .to_owned();
    let cleanup = SessionCleanup {
        kind: OfficeKind::Slides,
        session_id: sid.clone(),
    };
    Ok((sid, cleanup))
}

pub(super) fn run_slides_read(
    artifact: &StoredArtifact,
    author: Option<String>,
    slide: Option<u32>,
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_slides_session(artifact, author)?;
    let data =
        slides::read(sid, slide).map_err(|e| OfficeWorkerError::InvalidRequest { message: e })?;
    Ok(ExecOutcome {
        changed: false,
        data,
        updated_bytes: None,
        binary_output: None,
        mime_type: None,
    })
}

pub(super) fn run_slides_edit(
    artifact: &StoredArtifact,
    author: Option<String>,
    ops: &[Value],
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_slides_session(artifact, author)?;
    let res = slides::apply_batch(sid.clone(), ops.to_vec())
        .map_err(|e| OfficeWorkerError::InvalidRequest { message: e })?;
    let changed = res["changed"].as_bool().unwrap_or(false);
    let updated_bytes = if changed {
        Some(
            slides::export(sid, "pptx".to_owned(), None, None)
                .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?,
        )
    } else {
        None
    };
    Ok(ExecOutcome {
        changed,
        data: json!({
            "changed": changed,
            "count": res["count"],
            "ids": res["ids"],
        }),
        updated_bytes,
        binary_output: None,
        mime_type: None,
    })
}

pub(super) fn run_slides_render(
    artifact: &StoredArtifact,
    author: Option<String>,
    slide_index: u32,
    width_px: Option<u32>,
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_slides_session(artifact, author)?;
    let png = slides::export(sid, "png".to_owned(), Some(slide_index), width_px)
        .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?;
    Ok(ExecOutcome {
        changed: false,
        data: json!({ "slideIndex": slide_index, "bytes": png.len() }),
        updated_bytes: None,
        binary_output: Some(png),
        mime_type: Some("image/png".to_owned()),
    })
}

pub(super) fn run_slides_export(
    artifact: &StoredArtifact,
    author: Option<String>,
    format: &str,
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_slides_session(artifact, author)?;
    let bytes = slides::export(sid, format.to_owned(), None, None)
        .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?;
    Ok(ExecOutcome {
        changed: false,
        data: json!({ "format": format, "bytes": bytes.len() }),
        updated_bytes: None,
        binary_output: Some(bytes),
        mime_type: Some("application/octet-stream".to_owned()),
    })
}

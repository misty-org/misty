//! Per-engine Docs, Sheets, and Slides headless runners for `headless_office`.

use misty_office::{docs, sheets, slides};
use serde_json::{json, Value};

use super::{reads, OfficeKind, OfficeWorkerError, StoredArtifact};
use crate::documents::agent_ops;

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
    let data = reads::document(&artifact.bytes, author.as_deref()).map_err(|e| {
        OfficeWorkerError::EngineFailure {
            message: format!("Could not read `{}`: {e}", artifact.filename),
        }
    })?;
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

/// What an edit leaves behind. A step that fails is an `Err` before this, so nothing of its call is ever saved.
fn edited(done: &agent_ops::Done, updated_bytes: Option<Vec<u8>>) -> ExecOutcome {
    ExecOutcome {
        changed: done.changed,
        data: done.data(),
        updated_bytes,
        binary_output: None,
        mime_type: None,
    }
}

fn wrong_step(message: String) -> OfficeWorkerError {
    OfficeWorkerError::InvalidRequest { message }
}

pub(super) fn run_docs_edit(
    artifact: &StoredArtifact,
    author: Option<String>,
    ops: &[Value],
) -> Result<ExecOutcome, OfficeWorkerError> {
    if !agent_ops::all_raw("docs", ops) {
        let (done, file) =
            agent_ops::edit_docs(&artifact.bytes, author.as_deref(), ops).map_err(wrong_step)?;
        return Ok(edited(&done, file));
    }
    // The engine's own actions need a caret, which only a session keeps from one to the next.
    let (sid, _guard) = open_docs_session(artifact, author)?;
    let done = agent_ops::run_docs_actions(&sid, ops).map_err(wrong_step)?;
    let file = done
        .changed
        .then(|| docs::export(sid, "docx".to_owned()))
        .transpose()
        .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?;
    Ok(edited(&done, file))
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
    let data = reads::cells(&sid, sheet, range).map_err(wrong_step)?;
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
    ops: &[Value],
) -> Result<ExecOutcome, OfficeWorkerError> {
    let (sid, _guard) = open_sheets_session(artifact, author)?;
    let done = agent_ops::edit_sheets(&sid, ops).map_err(wrong_step)?;
    // A workbook with macros has to stay one, or it doesn't open any more.
    let macros = artifact.filename.to_ascii_lowercase().ends_with(".xlsm");
    let format = if macros { "xlsm" } else { "xlsx" };
    let file = done
        .changed
        .then(|| sheets::export(sid, format.to_owned()))
        .transpose()
        .map_err(|e| OfficeWorkerError::EngineFailure { message: e })?;
    Ok(edited(&done, file))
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
    let data = reads::deck(&sid, slide).map_err(wrong_step)?;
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
    let (done, file) = agent_ops::edit_slides(&sid, ops).map_err(wrong_step)?;
    Ok(edited(&done, file))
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

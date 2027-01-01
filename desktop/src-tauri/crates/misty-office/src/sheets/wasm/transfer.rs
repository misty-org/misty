use super::*;
use crate::sheets::import::{
    CompatibilityEntry, CompatibilityReport, ModelOutcome, RetentionOutcome,
};
use crate::sheets::model::SnapshotLimits;
use crate::sheets::model::transfer::{TransferReader, TransferWriter};

thread_local! {
    static OUTGOING: RefCell<Option<TransferWriter>> = const { RefCell::new(None) };
    static INCOMING: RefCell<Option<TransferReader>> = const { RefCell::new(None) };
}

#[wasm_bindgen]
pub fn session_transfer_begin() -> Result<f64, JsError> {
    let workbook =
        with_session(|s| s.workbook().clone()).ok_or_else(|| JsError::new("no session"))?;
    let writer = TransferWriter::new(workbook);
    let total = writer.total_items() as f64;
    OUTGOING.with(|cell| *cell.borrow_mut() = Some(writer));
    Ok(total)
}

#[wasm_bindgen]
pub fn session_transfer_next(max_items: u32) -> Result<Vec<u8>, JsError> {
    OUTGOING.with(|cell| {
        let mut guard = cell.borrow_mut();
        let writer = guard
            .as_mut()
            .ok_or_else(|| JsError::new("no transfer under way"))?;
        match writer.next_part(max_items as usize).map_err(js)? {
            Some(part) => Ok(part),
            None => {
                *guard = None;
                Ok(Vec::new())
            }
        }
    })
}

#[wasm_bindgen]
pub fn session_transfer_sent() -> f64 {
    OUTGOING.with(|cell| {
        cell.borrow()
            .as_ref()
            .map_or(0.0, |w| w.sent_items() as f64)
    })
}

#[wasm_bindgen]
pub fn session_transfer_cancel() {
    OUTGOING.with(|cell| *cell.borrow_mut() = None);
}

#[wasm_bindgen]
pub fn session_receive_begin() {
    INCOMING.with(|cell| *cell.borrow_mut() = Some(TransferReader::new(SnapshotLimits::default())));
}

#[wasm_bindgen]
pub fn session_receive_part(part: &[u8]) -> Result<f64, JsError> {
    INCOMING.with(|cell| {
        let mut guard = cell.borrow_mut();
        let reader = guard
            .as_mut()
            .ok_or_else(|| JsError::new("no transfer being received"))?;
        match reader.push(part) {
            Ok(()) => Ok(reader.received_items() as f64),
            Err(err) => {
                *guard = None;
                Err(js(err))
            }
        }
    })
}

#[wasm_bindgen]
pub fn session_receive_cancel() {
    INCOMING.with(|cell| *cell.borrow_mut() = None);
}

fn received() -> Result<Workbook, JsError> {
    let reader = INCOMING
        .with(|cell| cell.borrow_mut().take())
        .ok_or_else(|| JsError::new("no transfer being received"))?;
    reader.finish().map_err(js)
}

#[wasm_bindgen]
pub fn session_receive_finish_opened(
    ext: &str,
    report: &str,
    source: &[u8],
) -> Result<(), JsError> {
    let format = crate::sheets::sdk::SessionFormat::for_extension(ext)
        .ok_or_else(|| JsError::new(&format!(".{ext} is not a format this build can open")))?;
    let report = report_from_json(report)?;
    let workbook = received()?;
    set_session(WorkbookSession::from_opened(
        workbook,
        format,
        report,
        Some(source.to_vec()),
        crate::sheets::sdk::SessionConfig::new(),
    ));
    Ok(())
}

#[wasm_bindgen]
pub fn session_receive_finish_copy(ext: &str) -> Result<(), JsError> {
    let format = crate::sheets::sdk::SessionFormat::for_extension(ext)
        .ok_or_else(|| JsError::new(&format!(".{ext} is not a format")))?;
    let workbook = received()?;
    set_session(WorkbookSession::from_opened(
        workbook,
        format,
        CompatibilityReport::default(),
        None,
        crate::sheets::sdk::SessionConfig::new(),
    ));
    Ok(())
}

#[wasm_bindgen]
pub fn session_save_is_verbatim(ext: &str) -> bool {
    let Some(format) = crate::sheets::sdk::SessionFormat::for_extension(ext)
        .filter(|f| f.extension().eq_ignore_ascii_case(ext))
    else {
        return false;
    };
    with_session(|s| s.is_unmodified() && s.format() == format).unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_opened_report() -> String {
    let entries = with_session(|s| s.compatibility_report().entries()).unwrap_or_default();
    let rows: Vec<serde_json::Value> = entries
        .into_iter()
        .map(|e| {
            serde_json::json!([
                e.feature,
                model_name(e.model),
                retention_name(e.retention),
                e.count
            ])
        })
        .collect();
    serde_json::Value::Array(rows).to_string()
}

fn model_name(m: ModelOutcome) -> &'static str {
    match m {
        ModelOutcome::Mapped => "mapped",
        ModelOutcome::Degraded => "degraded",
        ModelOutcome::Omitted => "omitted",
    }
}

fn retention_name(r: RetentionOutcome) -> &'static str {
    match r {
        RetentionOutcome::Preserved => "preserved",
        RetentionOutcome::NotRetained => "not-retained",
        RetentionOutcome::NotApplicable => "not-applicable",
    }
}

fn report_from_json(text: &str) -> Result<CompatibilityReport, JsError> {
    let bad = || JsError::new("not an import report");
    let rows: Vec<(String, String, String, u64)> = serde_json::from_str(text).map_err(|_| bad())?;
    let mut entries = Vec::with_capacity(rows.len());
    for (feature, model, retention, count) in rows {
        let model = match model.as_str() {
            "mapped" => ModelOutcome::Mapped,
            "degraded" => ModelOutcome::Degraded,
            "omitted" => ModelOutcome::Omitted,
            _ => return Err(bad()),
        };
        let retention = match retention.as_str() {
            "preserved" => RetentionOutcome::Preserved,
            "not-retained" => RetentionOutcome::NotRetained,
            "not-applicable" => RetentionOutcome::NotApplicable,
            _ => return Err(bad()),
        };
        entries.push(CompatibilityEntry {
            feature,
            model,
            retention,
            count,
        });
    }
    Ok(CompatibilityReport::from_entries(entries))
}

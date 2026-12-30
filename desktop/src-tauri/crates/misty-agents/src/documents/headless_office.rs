//! Headless Office Document Worker (Milestone 14).
//!
//! Runs typed Docs, Sheets, and Slides operations without any open UI window:
//! - **Per-file serialized queue** keyed by `(space_id, artifact_id)`.
//! - **Optimistic concurrency**: verifies `base_version` before executing and
//!   atomically on save; skips saving when `changed == false`; rejects stale
//!   version conflicts cleanly instead of overwriting concurrent human edits.
//! - **Native format preservation**: NEVER silently overwrites `.csv`, `.tsv`,
//!   `.psv`, `.ods`, `.odt`, `.rtf`, `.doc`, `.xls`, or `.ppt` files with
//!   `.docx`/`.xlsx`/`.pptx` bytes — refuses with an explicit message offering
//!   a converted copy under a new filename, and creates that copy only when
//!   explicitly requested while leaving the original untouched.
//! - **Headless page/slide PNG rendering**: returns real PNG image bytes for
//!   Docs pages and Slides slides for visual inspection without an open window.

#[path = "headless_office_reads.rs"]
pub(crate) mod reads;
#[path = "headless_office_runners.rs"]
mod runners;
#[path = "headless_office_store.rs"]
mod store;

pub use store::InMemoryArtifactStore;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Unique key identifying one artifact in a Space for per-file serialization.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactKey {
    pub space_id: String,
    pub artifact_id: String,
}

impl ArtifactKey {
    pub fn new(space_id: impl Into<String>, artifact_id: impl Into<String>) -> Self {
        Self {
            space_id: space_id.into(),
            artifact_id: artifact_id.into(),
        }
    }
}

/// Snapshot of an artifact loaded from storage.
#[derive(Debug, Clone)]
pub struct StoredArtifact {
    pub key: ArtifactKey,
    pub filename: String,
    pub version: u64,
    pub bytes: Vec<u8>,
}

/// Errors returned by the headless Office worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum OfficeWorkerError {
    NotFound {
        message: String,
    },
    VersionConflict {
        expected: u64,
        actual: u64,
        message: String,
    },
    NativeFormatPreservationRequired {
        original_filename: String,
        original_format: String,
        target_format: String,
        suggested_converted_filename: String,
        message: String,
    },
    InvalidRequest {
        message: String,
    },
    EngineFailure {
        message: String,
    },
    StorageFailure {
        message: String,
    },
}

impl std::fmt::Display for OfficeWorkerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound { message }
            | Self::VersionConflict { message, .. }
            | Self::NativeFormatPreservationRequired { message, .. }
            | Self::InvalidRequest { message }
            | Self::EngineFailure { message }
            | Self::StorageFailure { message } => f.write_str(message),
        }
    }
}

impl std::error::Error for OfficeWorkerError {}

/// Which Office engine handles a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OfficeKind {
    Docs,
    Sheets,
    Slides,
}

impl OfficeKind {
    pub fn native_ooxml_extension(self) -> &'static str {
        match self {
            Self::Docs => "docx",
            Self::Sheets => "xlsx",
            Self::Slides => "pptx",
        }
    }
}

/// Typed command executed by `HeadlessOfficeWorker`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "camelCase")]
pub enum OfficeCommand {
    DocsRead,
    DocsFind {
        query: String,
        #[serde(default)]
        match_case: bool,
    },
    /// The steps are as `crate::tools::office_ops` lists them, or the engine's own `{action, payload}`. The same goes
    /// for sheets and slides.
    DocsEdit {
        ops: Vec<Value>,
    },
    DocsRenderPage {
        page_index: u32,
        width_px: Option<u32>,
    },
    DocsExport {
        format: String,
    },
    SheetsRead {
        sheet: Option<Value>,
        range: Option<String>,
    },
    SheetsEdit {
        ops: Vec<Value>,
    },
    SheetsExport {
        format: String,
    },
    SlidesRead {
        slide: Option<u32>,
    },
    SlidesEdit {
        ops: Vec<Value>,
    },
    SlidesRenderSlide {
        slide_index: u32,
        width_px: Option<u32>,
    },
    SlidesExport {
        format: String,
    },
}

/// One of the Docs engine's own actions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypedDocOp {
    pub action: String,
    #[serde(default)]
    pub payload: Value,
}

impl From<TypedDocOp> for Value {
    fn from(op: TypedDocOp) -> Self {
        json!({ "action": op.action, "payload": op.payload })
    }
}

/// One of the Sheets engine's own actions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypedSheetOp {
    pub action: String,
    #[serde(default)]
    pub payload: Value,
}

impl From<TypedSheetOp> for Value {
    fn from(op: TypedSheetOp) -> Self {
        json!({ "action": op.action, "payload": op.payload })
    }
}

impl OfficeCommand {
    pub fn kind(&self) -> OfficeKind {
        match self {
            Self::DocsRead
            | Self::DocsFind { .. }
            | Self::DocsEdit { .. }
            | Self::DocsRenderPage { .. }
            | Self::DocsExport { .. } => OfficeKind::Docs,
            Self::SheetsRead { .. } | Self::SheetsEdit { .. } | Self::SheetsExport { .. } => {
                OfficeKind::Sheets
            }
            Self::SlidesRead { .. }
            | Self::SlidesEdit { .. }
            | Self::SlidesRenderSlide { .. }
            | Self::SlidesExport { .. } => OfficeKind::Slides,
        }
    }

    pub fn is_mutating(&self) -> bool {
        matches!(
            self,
            Self::DocsEdit { .. } | Self::SheetsEdit { .. } | Self::SlidesEdit { .. }
        )
    }
}

/// Request sent to `HeadlessOfficeWorker::execute`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficeWorkerRequest {
    pub key: ArtifactKey,
    /// Optimistic concurrency version expected by the caller for mutating commands.
    pub base_version: Option<u64>,
    pub author: Option<String>,
    /// Optional new filename when explicitly opting to save a converted OOXML copy
    /// of a non-OOXML native file (`.csv`, `.ods`, `.odt`, `.rtf`).
    pub converted_copy_name: Option<String>,
    pub command: OfficeCommand,
}

/// Result returned by `HeadlessOfficeWorker::execute`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficeWorkerResult {
    pub version: u64,
    pub changed: bool,
    pub saved: bool,
    pub converted_copy: Option<ConvertedCopyInfo>,
    pub data: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binary_output: Option<Vec<u8>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertedCopyInfo {
    pub artifact_id: String,
    pub filename: String,
    pub version: u64,
}

/// Storage backend trait for loading and atomically updating Space artifacts.
pub trait ArtifactStore: Send + Sync {
    fn load(&self, key: &ArtifactKey) -> Result<StoredArtifact, OfficeWorkerError>;

    /// Atomically saves `new_bytes` ONLY if the stored version still equals
    /// `expected_version`, returning the incremented version or `VersionConflict`.
    fn save_if_version(
        &self,
        key: &ArtifactKey,
        expected_version: u64,
        new_bytes: Vec<u8>,
    ) -> Result<u64, OfficeWorkerError>;

    /// Saves a converted OOXML copy under `new_filename`, leaving the original untouched.
    fn create_converted_copy(
        &self,
        source_key: &ArtifactKey,
        new_filename: &str,
        bytes: Vec<u8>,
    ) -> Result<StoredArtifact, OfficeWorkerError>;
}

/// Non-OOXML extensions that must NEVER be silently overwritten with `.docx`/`.xlsx`/`.pptx` bytes.
const PROTECTED_NATIVE_EXTENSIONS: &[&str] = &[
    "csv", "tsv", "psv", "ods", "odt", "rtf", "doc", "xls", "ppt", "docm", "pptm",
];

fn extension_of(filename: &str) -> String {
    Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn suggested_converted_name(original_filename: &str, target_ext: &str) -> String {
    let stem = Path::new(original_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("converted");
    format!("{stem}.{target_ext}")
}

fn validate_converted_copy_name(
    name: &str,
    required_ext: &str,
) -> Result<String, OfficeWorkerError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.starts_with('.')
    {
        return Err(OfficeWorkerError::InvalidRequest {
            message: format!("Invalid converted copy filename `{name}`."),
        });
    }
    let ext = extension_of(trimmed);
    if ext != required_ext {
        return Err(OfficeWorkerError::InvalidRequest {
            message: format!(
                "Converted copy `{trimmed}` must use the `.{required_ext}` extension."
            ),
        });
    }
    Ok(trimmed.to_owned())
}

/// Checks native format preservation rules before saving mutated OOXML bytes.
pub fn check_native_format_preservation(
    original_filename: &str,
    kind: OfficeKind,
    converted_copy_name: Option<&str>,
) -> Result<Option<String>, OfficeWorkerError> {
    let ext = extension_of(original_filename);
    let target_ext = kind.native_ooxml_extension();
    if PROTECTED_NATIVE_EXTENSIONS.contains(&ext.as_str()) {
        if let Some(copy_name) = converted_copy_name {
            let valid = validate_converted_copy_name(copy_name, target_ext)?;
            return Ok(Some(valid));
        }
        let suggested = suggested_converted_name(original_filename, target_ext);
        return Err(OfficeWorkerError::NativeFormatPreservationRequired {
            original_filename: original_filename.to_owned(),
            original_format: ext.clone(),
            target_format: target_ext.to_owned(),
            suggested_converted_filename: suggested.clone(),
            message: format!(
                "Cannot overwrite native `.{ext}` file `{original_filename}` with `.{target_ext}` bytes. \
                 Preserve the original file and save a converted copy as `{suggested}` instead."
            ),
        });
    }
    Ok(None)
}

/// Serialized headless Office worker backed by any `ArtifactStore`.
pub struct HeadlessOfficeWorker<S: ArtifactStore> {
    store: Arc<S>,
    queues: Mutex<HashMap<ArtifactKey, Arc<tokio::sync::Mutex<()>>>>,
}

impl<S: ArtifactStore + 'static> HeadlessOfficeWorker<S> {
    pub fn new(store: Arc<S>) -> Self {
        Self {
            store,
            queues: Mutex::new(HashMap::new()),
        }
    }

    fn queue_for(
        &self,
        key: &ArtifactKey,
    ) -> Result<Arc<tokio::sync::Mutex<()>>, OfficeWorkerError> {
        let mut map = self
            .queues
            .lock()
            .map_err(|_| OfficeWorkerError::EngineFailure {
                message: "Headless office worker queue lock poisoned.".to_owned(),
            })?;
        Ok(map
            .entry(key.clone())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone())
    }

    /// Executes a typed Office command serialized per `(space_id, artifact_id)`.
    pub async fn execute(
        &self,
        request: OfficeWorkerRequest,
    ) -> Result<OfficeWorkerResult, OfficeWorkerError> {
        let lock = self.queue_for(&request.key)?;
        let _guard = lock.lock().await;
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || execute_serialized(store.as_ref(), request))
            .await
            .map_err(|e| OfficeWorkerError::EngineFailure {
                message: format!("Headless office task panicked: {e}"),
            })?
    }
}

fn execute_serialized<S: ArtifactStore>(
    store: &S,
    request: OfficeWorkerRequest,
) -> Result<OfficeWorkerResult, OfficeWorkerError> {
    let artifact = store.load(&request.key)?;
    let kind = request.command.kind();

    // 1. Optimistic concurrency check BEFORE mutating.
    if request.command.is_mutating() {
        let expected = request
            .base_version
            .ok_or_else(|| OfficeWorkerError::InvalidRequest {
                message:
                    "Mutating Office commands require `baseVersion` for optimistic concurrency."
                        .to_owned(),
            })?;
        if artifact.version != expected {
            return Err(OfficeWorkerError::VersionConflict {
                expected,
                actual: artifact.version,
                message: format!(
                    "Version conflict for `{}`: expected version {expected}, but current version is {}. Reload before editing.",
                    artifact.filename, artifact.version
                ),
            });
        }
    }

    // 2. Native format preservation guard BEFORE executing edits.
    let copy_target_name = if request.command.is_mutating() {
        check_native_format_preservation(
            &artifact.filename,
            kind,
            request.converted_copy_name.as_deref(),
        )?
    } else {
        None
    };

    // 3. Execute against the underlying pure-Rust Office engine.
    let exec = match request.command {
        OfficeCommand::DocsRead => runners::run_docs_read(&artifact, request.author),
        OfficeCommand::DocsFind { query, match_case } => {
            runners::run_docs_find(&artifact, request.author, &query, match_case)
        }
        OfficeCommand::DocsEdit { ops } => runners::run_docs_edit(&artifact, request.author, &ops),
        OfficeCommand::DocsRenderPage {
            page_index,
            width_px,
        } => runners::run_docs_render(&artifact, request.author, page_index, width_px),
        OfficeCommand::DocsExport { format } => {
            runners::run_docs_export(&artifact, request.author, &format)
        }
        OfficeCommand::SheetsRead { sheet, range } => {
            runners::run_sheets_read(&artifact, request.author, sheet, range)
        }
        OfficeCommand::SheetsEdit { ops } => {
            runners::run_sheets_edit(&artifact, request.author, &ops)
        }
        OfficeCommand::SheetsExport { format } => {
            runners::run_sheets_export(&artifact, request.author, &format)
        }
        OfficeCommand::SlidesRead { slide } => {
            runners::run_slides_read(&artifact, request.author, slide)
        }
        OfficeCommand::SlidesEdit { ops } => {
            runners::run_slides_edit(&artifact, request.author, &ops)
        }
        OfficeCommand::SlidesRenderSlide {
            slide_index,
            width_px,
        } => runners::run_slides_render(&artifact, request.author, slide_index, width_px),
        OfficeCommand::SlidesExport { format } => {
            runners::run_slides_export(&artifact, request.author, &format)
        }
    }?;

    // 4. Skip saving completely when `changed == false`.
    if !exec.changed {
        return Ok(OfficeWorkerResult {
            version: artifact.version,
            changed: false,
            saved: false,
            converted_copy: None,
            data: exec.data,
            binary_output: exec.binary_output,
            mime_type: exec.mime_type,
        });
    }

    let new_bytes = exec
        .updated_bytes
        .ok_or_else(|| OfficeWorkerError::EngineFailure {
            message: "Mutating Office command reported changes without exported bytes.".to_owned(),
        })?;

    // 5. Save either as an explicit converted copy or via optimistic CAS on the original.
    if let Some(copy_name) = copy_target_name {
        let created = store.create_converted_copy(&request.key, &copy_name, new_bytes)?;
        return Ok(OfficeWorkerResult {
            version: artifact.version,
            changed: true,
            saved: true,
            converted_copy: Some(ConvertedCopyInfo {
                artifact_id: created.key.artifact_id,
                filename: created.filename,
                version: created.version,
            }),
            data: exec.data,
            binary_output: exec.binary_output,
            mime_type: exec.mime_type,
        });
    }

    let expected = request.base_version.unwrap_or(artifact.version);
    let new_version = store.save_if_version(&request.key, expected, new_bytes)?;
    Ok(OfficeWorkerResult {
        version: new_version,
        changed: true,
        saved: true,
        converted_copy: None,
        data: exec.data,
        binary_output: exec.binary_output,
        mime_type: exec.mime_type,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use misty_office::{docs, slides};

    fn blank_docx() -> Vec<u8> {
        let opened = docs::open(None, None).unwrap();
        let sid = opened["sessionId"].as_str().unwrap().to_owned();
        docs::action(
            sid.clone(),
            "insertText".into(),
            Some(json!({ "text": "Initial paragraph" })),
        )
        .unwrap();
        let bytes = docs::export(sid.clone(), "docx".into()).unwrap();
        docs::close(sid).unwrap();
        bytes
    }

    fn blank_pptx() -> Vec<u8> {
        let opened = slides::open(None, None, None).unwrap();
        let sid = opened["sessionId"].as_str().unwrap().to_owned();
        let bytes = slides::export(sid.clone(), "pptx".into(), None, None).unwrap();
        slides::close(sid).unwrap();
        bytes
    }

    #[tokio::test]
    async fn optimistic_version_conflict_and_skip_unchanged_save() {
        let store = Arc::new(InMemoryArtifactStore::default());
        let key = ArtifactKey::new("space-1", "doc-1");
        store.insert(StoredArtifact {
            key: key.clone(),
            filename: "plan.docx".into(),
            version: 1,
            bytes: blank_docx(),
        });
        let worker = HeadlessOfficeWorker::new(Arc::clone(&store));

        // 1. No-op edit (`find` via DocsEdit, changed == false) MUST skip saving & keep version 1.
        let noop = worker
            .execute(OfficeWorkerRequest {
                key: key.clone(),
                base_version: Some(1),
                author: Some("Bot".into()),
                converted_copy_name: None,
                command: OfficeCommand::DocsEdit {
                    ops: vec![TypedDocOp {
                        action: "find".into(),
                        payload: json!({ "query": "Initial" }),
                    }
                    .into()],
                },
            })
            .await
            .unwrap();
        assert!(!noop.changed);
        assert!(!noop.saved);
        assert_eq!(noop.version, 1);

        // 2. Real edit at base_version 1 succeeds and bumps version to 2.
        let edited = worker
            .execute(OfficeWorkerRequest {
                key: key.clone(),
                base_version: Some(1),
                author: Some("Bot".into()),
                converted_copy_name: None,
                command: OfficeCommand::DocsEdit {
                    ops: vec![TypedDocOp {
                        action: "insertText".into(),
                        payload: json!({ "text": " Updated" }),
                    }
                    .into()],
                },
            })
            .await
            .unwrap();
        assert!(edited.changed);
        assert!(edited.saved);
        assert_eq!(edited.version, 2);

        // 3. Stale edit with base_version 1 MUST fail with VersionConflict instead of overwriting!
        let conflict = worker
            .execute(OfficeWorkerRequest {
                key: key.clone(),
                base_version: Some(1),
                author: Some("StaleBot".into()),
                converted_copy_name: None,
                command: OfficeCommand::DocsEdit {
                    ops: vec![TypedDocOp {
                        action: "insertText".into(),
                        payload: json!({ "text": " Clobber" }),
                    }
                    .into()],
                },
            })
            .await
            .unwrap_err();
        assert!(matches!(
            conflict,
            OfficeWorkerError::VersionConflict {
                expected: 1,
                actual: 2,
                ..
            }
        ));
    }

    #[tokio::test]
    async fn preserves_native_csv_ods_odt_rtf_and_offers_converted_copy() {
        let store = Arc::new(InMemoryArtifactStore::default());
        let csv_key = ArtifactKey::new("space-1", "csv-1");
        let original_csv = b"Name,Total\nAlpha,10\n".to_vec();
        store.insert(StoredArtifact {
            key: csv_key.clone(),
            filename: "budget.csv".into(),
            version: 1,
            bytes: original_csv.clone(),
        });
        let worker = HeadlessOfficeWorker::new(Arc::clone(&store));

        // Attempting to edit `.csv` without `converted_copy_name` refuses & suggests `budget.xlsx`.
        let err = worker
            .execute(OfficeWorkerRequest {
                key: csv_key.clone(),
                base_version: Some(1),
                author: Some("Bot".into()),
                converted_copy_name: None,
                command: OfficeCommand::SheetsEdit {
                    ops: vec![TypedSheetOp {
                        action: "setCell".into(),
                        payload: json!({ "cell": "B2", "input": "99" }),
                    }
                    .into()],
                },
            })
            .await
            .unwrap_err();
        match err {
            OfficeWorkerError::NativeFormatPreservationRequired {
                original_format,
                suggested_converted_filename,
                ..
            } => {
                assert_eq!(original_format, "csv");
                assert_eq!(suggested_converted_filename, "budget.xlsx");
            }
            other => panic!("expected NativeFormatPreservationRequired, got {other:?}"),
        }
        assert_eq!(store.get(&csv_key).unwrap().bytes, original_csv);

        // Check `.ods`, `.odt`, and `.rtf` guards directly.
        assert!(matches!(
            check_native_format_preservation("report.ods", OfficeKind::Sheets, None),
            Err(OfficeWorkerError::NativeFormatPreservationRequired { .. })
        ));
        assert!(matches!(
            check_native_format_preservation("letter.odt", OfficeKind::Docs, None),
            Err(OfficeWorkerError::NativeFormatPreservationRequired { .. })
        ));
        assert!(matches!(
            check_native_format_preservation("memo.rtf", OfficeKind::Docs, None),
            Err(OfficeWorkerError::NativeFormatPreservationRequired { .. })
        ));

        // Explicit `converted_copy_name` creates `.xlsx` copy and preserves `.csv`!
        let converted = worker
            .execute(OfficeWorkerRequest {
                key: csv_key.clone(),
                base_version: Some(1),
                author: Some("Bot".into()),
                converted_copy_name: Some("budget.xlsx".into()),
                command: OfficeCommand::SheetsEdit {
                    ops: vec![TypedSheetOp {
                        action: "setCell".into(),
                        payload: json!({ "cell": "B2", "input": "99" }),
                    }
                    .into()],
                },
            })
            .await
            .unwrap();
        assert!(converted.changed);
        assert!(converted.saved);
        let copy = converted.converted_copy.unwrap();
        assert_eq!(copy.filename, "budget.xlsx");
        assert_eq!(store.get(&csv_key).unwrap().bytes, original_csv);
        let copy_stored = store
            .get(&ArtifactKey::new("space-1", copy.artifact_id))
            .unwrap();
        assert!(copy_stored.bytes.starts_with(b"PK"));
    }

    #[tokio::test]
    async fn renders_real_png_bytes_headlessly_for_docs_and_slides() {
        let store = Arc::new(InMemoryArtifactStore::default());
        let doc_key = ArtifactKey::new("space-1", "doc-render");
        let slide_key = ArtifactKey::new("space-1", "slide-render");
        store.insert(StoredArtifact {
            key: doc_key.clone(),
            filename: "brief.docx".into(),
            version: 1,
            bytes: blank_docx(),
        });
        store.insert(StoredArtifact {
            key: slide_key.clone(),
            filename: "deck.pptx".into(),
            version: 1,
            bytes: blank_pptx(),
        });
        let worker = HeadlessOfficeWorker::new(store);

        let doc_png = worker
            .execute(OfficeWorkerRequest {
                key: doc_key,
                base_version: None,
                author: None,
                converted_copy_name: None,
                command: OfficeCommand::DocsRenderPage {
                    page_index: 0,
                    width_px: Some(640),
                },
            })
            .await
            .unwrap();
        assert_eq!(doc_png.mime_type.as_deref(), Some("image/png"));
        assert!(doc_png
            .binary_output
            .as_deref()
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n"));

        let slide_png = worker
            .execute(OfficeWorkerRequest {
                key: slide_key,
                base_version: None,
                author: None,
                converted_copy_name: None,
                command: OfficeCommand::SlidesRenderSlide {
                    slide_index: 0,
                    width_px: Some(640),
                },
            })
            .await
            .unwrap();
        assert_eq!(slide_png.mime_type.as_deref(), Some("image/png"));
        assert!(slide_png
            .binary_output
            .as_deref()
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    fn edit(key: &ArtifactKey, command: OfficeCommand) -> OfficeWorkerRequest {
        OfficeWorkerRequest {
            key: key.clone(),
            base_version: Some(1),
            author: Some("Bot".into()),
            converted_copy_name: None,
            command,
        }
    }

    #[tokio::test]
    async fn a_step_that_fails_leaves_the_file_as_it_was() {
        let store = Arc::new(InMemoryArtifactStore::default());
        let worker = HeadlessOfficeWorker::new(Arc::clone(&store));
        let bad = json!({ "op": "teleport" });
        let calls = [
            ("a.docx", json!({ "op": "insert", "text": "New" })),
            ("a.xlsx", json!({ "op": "set_cells", "cells": { "A1": 2 } })),
            ("a.pptx", json!({ "op": "slide_add", "title": "New" })),
        ];
        for (name, good) in calls {
            let key = ArtifactKey::new("space-1", name);
            let bytes = crate::documents::document_from_text(name, "Old")
                .unwrap()
                .unwrap();
            store.insert(StoredArtifact {
                key: key.clone(),
                filename: name.into(),
                version: 1,
                bytes: bytes.clone(),
            });
            let command = |ops: Vec<Value>| match name {
                "a.docx" => OfficeCommand::DocsEdit { ops },
                "a.xlsx" => OfficeCommand::SheetsEdit { ops },
                _ => OfficeCommand::SlidesEdit { ops },
            };
            let failed = worker
                .execute(edit(&key, command(vec![good.clone(), bad.clone()])))
                .await
                .unwrap_err();
            assert!(
                matches!(&failed, OfficeWorkerError::InvalidRequest { message } if message.starts_with("ops[1]")),
                "{failed}"
            );
            let kept = store.load(&key).unwrap();
            assert_eq!((kept.version, kept.bytes == bytes), (1, true), "{name}");
            let done = worker
                .execute(edit(&key, command(vec![good])))
                .await
                .unwrap();
            assert_eq!((done.saved, done.version), (true, 2), "{name}");
        }
    }

    #[tokio::test]
    async fn a_workbook_for_macros_stays_one() {
        let store = Arc::new(InMemoryArtifactStore::default());
        let key = ArtifactKey::new("space-1", "book");
        let opened = misty_office::sheets::open(None, None, None).unwrap();
        let sid = opened["sessionId"].as_str().unwrap().to_owned();
        store.insert(StoredArtifact {
            key: key.clone(),
            filename: "Book.XLSM".into(),
            version: 1,
            bytes: misty_office::sheets::export(sid.clone(), "xlsm".into()).unwrap(),
        });
        misty_office::sheets::close(sid).unwrap();
        let ops = vec![json!({ "op": "set_cells", "cells": { "A1": 2 } })];
        let worker = HeadlessOfficeWorker::new(Arc::clone(&store));
        worker
            .execute(edit(&key, OfficeCommand::SheetsEdit { ops }))
            .await
            .unwrap();
        let bytes = store.load(&key).unwrap().bytes;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let types = zip.by_name("[Content_Types].xml").unwrap();
        assert!(std::io::read_to_string(types)
            .unwrap()
            .contains("macroEnabled"));
    }
}

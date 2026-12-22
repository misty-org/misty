//! A PDF-origin session in the main module, which links no PDF reader, no
//! importer, no OCR and no save planner (`docs/182` §17a).
//!
//! The import runs in the lazily loaded PDF module (`misty-docs-wasm-pdf`):
//! the webapp fetches it the first time a PDF is opened, drives its staged job
//! (`docs/182` §6) and hands this module two things — the job's package and
//! the original bytes it already holds. [`open_pdf_import`] turns them into a
//! session through the same `session_from_import` every other open uses. The
//! package names the original's length and hash, so a session is never built
//! over the wrong file.
//!
//! **Saving** a PDF-origin session as PDF is `misty-docs-io`'s
//! `export_pdf_session`: the retained original when unchanged, an incremental
//! update when that is safe, the semantic writer otherwise. What changed, and
//! whether it can be kept, is the PDF module's `planSave` (the import's
//! digests and the hayro half live there), which the webapp registers with
//! [`set_pdf_save_planner`] when it loads that module; this module lays out
//! the overlay and writes the update. With none registered, the save is
//! semantic and says `preserve_fallback.pdf_module_unavailable`.
//!
//! Why the save calls back rather than this module re-creating the reader's
//! state: re-reading the original's revision needs a PDF parser of hostile
//! input, and the only one this repository trusts is hayro (`docs/182` §19.1
//! rejected a second). Keeping it, and the digests, in one lazily loaded
//! module is the point of the split.
//!
//! **A PDF opens as a flowing document** (`docs/182` §4), as Word's PDF Reflow
//! and Google Docs open one: the PDF module finishes the staged import with
//! `finishReflowed`, and [`open_pdf_reflow`] opens that flowing document,
//! keeping the original only so the editor can open the PDF again ("Keep
//! exact page layout", "Recognise text"). It saves as DOCX by default; saved
//! as PDF it is a new file. [`open_pdf_import`] opens the fixed layout, the
//! explicit choice, and the only one whose save goes back into the original.
//! "Convert to flowing document" from a fixed-layout session is the same
//! finish over [`WasmDocument::pdf_original`].
//!
//! [`bundled_face`] is the other direction: the PDF module draws the standard
//! 14 with the Liberation faces this module ships, asked for by name.

use std::cell::RefCell;
use std::sync::Arc;

use misty_docs_io::pdf_wire::SaveAnswer;
use misty_docs_io::{PdfSavePlanner, import_pdf_package, import_pdf_reflow_package};
use misty_docs_model::SnapshotLimits;
use misty_docs_model::v1::Document;
use wasm_bindgen::prelude::*;

use crate::{MAX_WHOLE_LAYOUT_BLOCKS, WasmDocument, session_from_import, to_js};

/// Opens the PDF module's finished import as an editing session. `original`
/// is the file that was imported; it is retained for the exact save.
///
/// O(document): the snapshot parse and the layout, the cost of any open.
///
/// # Errors
///
/// A malformed package, an original that is not the imported file, or a
/// document the snapshot importer refuses.
#[wasm_bindgen(js_name = openPdfImport)]
pub fn open_pdf_import(package: &[u8], original: Vec<u8>) -> Result<WasmDocument, JsValue> {
    open(package, original).map_err(to_js)
}

/// [`open_pdf_import`] without `JsValue`.
pub(crate) fn open(package: &[u8], original: Vec<u8>) -> Result<WasmDocument, String> {
    let imported = import_pdf_package(package, original, SnapshotLimits::default())
        .map_err(|error| format!("open PDF: {error}"))?;
    session_from_import(imported, MAX_WHOLE_LAYOUT_BLOCKS)
}

/// Opens the PDF module's flowing package (the default open, and "Convert to
/// flowing document") as a flowing document. `original`, when given, must be
/// the PDF the package was made from; it is kept so the editor can open the
/// PDF again (in its exact layout, or with OCR), never written back: saved as
/// PDF the document is the semantic writer, reported. Without it the session
/// is not PDF-origin. Its import report is the whole import's, with
/// `pdf.import.layout_inferred`. O(document).
///
/// # Errors
///
/// A malformed package, an original that is not the converted file, or a
/// document the snapshot importer refuses.
#[wasm_bindgen(js_name = openPdfReflow)]
pub fn open_pdf_reflow(package: &[u8], original: Option<Vec<u8>>) -> Result<WasmDocument, JsValue> {
    open_reflow(package, original).map_err(to_js)
}

/// [`open_pdf_reflow`] without `JsValue`.
pub(crate) fn open_reflow(
    package: &[u8],
    original: Option<Vec<u8>>,
) -> Result<WasmDocument, String> {
    let imported = import_pdf_reflow_package(package, original, SnapshotLimits::default())
        .map_err(|error| format!("convert PDF: {error}"))?;
    session_from_import(imported, MAX_WHOLE_LAYOUT_BLOCKS)
}

#[wasm_bindgen]
impl WasmDocument {
    /// Whether this session was opened from a PDF and keeps its original:
    /// what "Convert to flowing document" and "Recognise text in scanned
    /// pages" are enabled by. O(1).
    #[wasm_bindgen(getter, js_name = pdfOrigin)]
    #[must_use]
    pub fn pdf_origin(&self) -> bool {
        self.format_state
            .source
            .as_ref()
            .is_some_and(|source| misty_docs_io::pdf_retained_original(source).is_some())
    }

    /// How this PDF-origin session was opened: `"flowing"` (the default open)
    /// or `"fixed"` ("Keep exact page layout"); empty for a session that is
    /// not PDF-origin. O(1).
    #[wasm_bindgen(getter, js_name = pdfLayout)]
    #[must_use]
    pub fn pdf_layout(&self) -> String {
        self.format_state
            .source
            .as_ref()
            .filter(|source| misty_docs_io::pdf_retained_original(source).is_some())
            .and_then(misty_docs_io::pdf_layout)
            .map_or_else(String::new, |layout| layout.as_str().to_owned())
    }

    /// The PDF this session was opened from, byte for byte, for the PDF
    /// module to import again (to reflow it, or to read its scans).
    /// `undefined` when the session is not PDF-origin. O(original): a copy.
    #[wasm_bindgen(js_name = pdfOriginal)]
    #[must_use]
    pub fn pdf_original(&self) -> Option<Vec<u8>> {
        self.format_state
            .source
            .as_ref()
            .and_then(misty_docs_io::pdf_retained_original)
            .map(<[u8]>::to_vec)
    }

    /// What OCR did when the PDF this session came from was imported, as JSON
    /// (`rasterPages`, `hybridPages`, `regionsRecognized`, `regionsSkipped`,
    /// `wordsKept`, `provider`); empty for a session not opened from a PDF.
    /// O(1).
    #[wasm_bindgen(getter, js_name = pdfOcrSummaryJson)]
    #[must_use]
    pub fn pdf_ocr_summary_json(&self) -> String {
        let Some(ocr) = self
            .format_state
            .source
            .as_ref()
            .and_then(misty_docs_io::pdf_ocr_record)
        else {
            return String::new();
        };
        serde_json::json!({
            "rasterPages": ocr.raster_pages,
            "hybridPages": ocr.hybrid_pages,
            "regionsRecognized": ocr.regions_recognized,
            "regionsSkipped": ocr.regions_skipped,
            "wordsKept": ocr.words_kept,
            "provider": ocr.provider,
        })
        .to_string()
    }
}

#[wasm_bindgen]
extern "C" {
    /// The host's bridge to the PDF module: `planSave(original, baseline,
    /// documentJson)` returns that module's `SaveAnswer` bytes.
    pub type PdfSaveHost;

    #[wasm_bindgen(method, catch, js_name = planSave)]
    fn plan_save(
        this: &PdfSaveHost,
        original: &[u8],
        baseline: &[u8],
        document_json: &[u8],
    ) -> Result<Vec<u8>, JsValue>;
}

impl PdfSavePlanner for PdfSaveHost {
    fn plan(&self, original: &Arc<Vec<u8>>, baseline: &[u8], document: &Document) -> SaveAnswer {
        let failed = || {
            SaveAnswer::Refused(misty_docs_io::pdf_wire::Refusal {
                reason: "pdf_module_failed".to_owned(),
                page: None,
            })
        };
        // The snapshot serializer the editor already links; the PDF module
        // parses it with the same limits as any shared snapshot.
        let Ok(json) = document.to_json() else {
            return failed();
        };
        let Ok(bytes) = self.plan_save(original, baseline, &json) else {
            return failed();
        };
        SaveAnswer::decode(&bytes).unwrap_or_else(|_| failed())
    }
}

thread_local! {
    /// The registered planner. One per module instance: the webapp loads one
    /// PDF module and registers it once.
    static PLANNER: RefCell<Option<Box<dyn PdfSavePlanner>>> = const { RefCell::new(None) };
}

/// Registers the PDF module's half of the byte-preserving save.
#[wasm_bindgen(js_name = setPdfSavePlanner)]
pub fn set_pdf_save_planner(host: PdfSaveHost) {
    install_planner(Box::new(host));
}

/// [`set_pdf_save_planner`] for any planner (the native tests' in-process
/// one).
pub(crate) fn install_planner(planner: Box<dyn PdfSavePlanner>) {
    PLANNER.with(|slot| *slot.borrow_mut() = Some(planner));
}

/// Runs `f` with the registered planner, if any.
pub(crate) fn with_planner<R>(f: impl FnOnce(Option<&dyn PdfSavePlanner>) -> R) -> R {
    PLANNER.with(|slot| f(slot.borrow().as_deref()))
}

/// The bytes of a face this module ships, for the PDF module's standard-14
/// resolver (`misty-docs-pdf-read` `provision`): `Liberation Sans`, `Serif` or
/// `Mono` in any style. `None` for anything else. O(face bytes): a copy.
///
/// Read through the layout crate's own functions (`fonts::family_name`,
/// `fonts::face_bytes`), never by naming a `fonts` constant here: a `const`
/// holding `include_bytes!` (or a table of them, `FAMILIES`) is emitted again
/// in every crate that names it. Naming the twelve `LIBERATION_*` constants
/// linked a second 4.35 MB copy; naming `FAMILIES` a second copy of every face
/// (measured, `docs/182` §17a).
#[wasm_bindgen(js_name = bundledFace)]
#[must_use]
pub fn bundled_face(family: &str, bold: bool, italic: bool) -> Option<Vec<u8>> {
    use misty_docs_layout::fonts;
    use misty_docs_layout::text::FontId;
    if !matches!(
        family,
        "Liberation Sans" | "Liberation Serif" | "Liberation Mono"
    ) {
        return None;
    }
    // A family's block is four ids from its regular face; the bundle is a few
    // dozen ids, so this is O(1).
    let base = (0..256).find(|id| fonts::family_name(FontId(*id)) == Some(family))?;
    let id = FontId(base + u32::from(bold) + (u32::from(italic) << 1));
    let bytes = fonts::face_bytes(id);
    // `face_bytes` answers the default face for an id it does not hold; a
    // viewer build's placeholder is empty.
    (fonts::family_name(id) == Some(family) && !bytes.is_empty()).then(|| bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_fourteen_faces_are_shipped_here() {
        for family in ["Liberation Sans", "Liberation Serif", "Liberation Mono"] {
            for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
                assert!(bundled_face(family, bold, italic).is_some(), "{family}");
            }
        }
        assert!(bundled_face("Foxit Sans", false, false).is_none());
    }
}

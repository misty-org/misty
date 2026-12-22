// SPDX-License-Identifier: Apache-2.0

//! Format-neutral document import/export contracts and deterministic dispatch.
//!
//! This crate is the adapter boundary described by doc 94. It does not parse or
//! write document formats itself: registered adapters map source bytes to the
//! normalized v1 model and back. The built-in registry ([`builtin_registry`])
//! covers DOCX, bounded ODT, normalized JSON and UTF-8 plain text both ways,
//! RTF import, and export-only DOTX, CommonMark, single-file HTML and PDF
//! ([`register_pdf_exporter`]), each with an explicit capability descriptor.
//! PDF import is a separate, explicit capability (feature `pdf-import`, then
//! `enable_pdf_import`): the built-in registry never imports PDF.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

mod artifact;
mod docx;
mod dotx;
mod error;
mod flow_builder;
mod format;
mod html;
mod markdown;
mod markdown_import;
mod normalized_json;
mod odt;
mod pdf;
#[cfg(feature = "pdf-source")]
mod pdf_preserve;
#[cfg(feature = "pdf-source")]
mod pdf_source;
mod registry;
mod report;
mod rtf;
mod text;

pub use artifact::{
    DocumentResources, ExportArtifact, ExportMode, ExportRequest, FormatProfile, ImportArtifact,
    ImportRequest, SourceEnvelope,
};
pub use docx::{
    DocxAdapter, builtin_registry, builtin_registry_with_format_limits,
    builtin_registry_with_limits, builtin_registry_with_package_limits,
};
pub use dotx::{DOTX_MIME, DotxAdapter};
pub use error::{AdapterError, IoError};
pub use flow_builder::list_level as default_list_level;
pub use format::{FormatDescriptor, FormatId, FormatIdError, formats};
pub use html::{HTML_MIME, HtmlAdapter, HtmlLimits};
pub use markdown::{MARKDOWN_MIME, MarkdownAdapter, MarkdownLimits};
// Own line, kept out of any sorted block (the repo's parallel-PR rule).
pub use markdown_import::LocalImageResolver;
pub use normalized_json::NormalizedJsonAdapter;
pub use odt::OdtAdapter;
pub use pdf::{PdfAdapter, register_pdf_exporter};
pub use registry::{
    DetectionRequest, FormatExporter, FormatImporter, FormatRegistry, FormatSelection,
    ProbeConfidence, ProbeRequest, ProbeResult,
};
pub use report::{
    CompatibilityEntry, CompatibilityReport, FeatureLocation, ModelOutcome, RetentionOutcome,
};
// Own line, kept out of any sorted block (the repo's parallel-PR rule).
pub use report::{RecoveryReport, RepairSeverity, SourceRepair};
pub use rtf::RtfAdapter;
#[cfg(feature = "pdf-source")]
pub use misty_docs_pdf_wire as pdf_wire;
#[cfg(feature = "pdf-source")]
pub use pdf_source::import_pdf_reflow_package;
#[cfg(feature = "pdf-source")]
pub use pdf_source::pdf_ocr_record;
#[cfg(feature = "pdf-source")]
pub use pdf_source::{PdfLayout, pdf_layout};
#[cfg(feature = "pdf-source")]
pub use pdf_source::{
    PdfSavePlanner, export_pdf_session, import_pdf_package, pdf_retained_original,
    pdf_session_artifact,
};
pub use text::{PlainTextAdapter, PlainTextLimits};

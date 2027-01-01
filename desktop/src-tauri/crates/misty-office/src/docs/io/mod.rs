// SPDX-License-Identifier: Apache-2.0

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
pub use report::{RecoveryReport, RepairSeverity, SourceRepair};
pub use rtf::RtfAdapter;
pub use text::{PlainTextAdapter, PlainTextLimits};

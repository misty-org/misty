use std::sync::Arc;

use crate::docs::layout::shape::ParleyShaper;
use crate::docs::pdf::PdfError;
use crate::docs::pdf::PdfExportOptions;
use crate::docs::pdf::PdfMediaSource;
use crate::docs::pdf::PdfSeverity;
use crate::docs::pdf::export_document_with_shaper;

use crate::docs::io::{
    AdapterError, CompatibilityEntry, CompatibilityReport, DocumentResources, ExportArtifact,
    ExportRequest, FeatureLocation, FormatDescriptor, FormatExporter, FormatId, FormatProfile,
    FormatRegistry, IoError, ModelOutcome, RetentionOutcome, formats,
};

const PDF_MIME: &str = "application/pdf";
const PDF_PROFILE: &str = "1.7";

#[derive(Debug)]
pub struct PdfAdapter {
    descriptor: FormatDescriptor,
    options: PdfExportOptions,
}

impl Default for PdfAdapter {
    fn default() -> Self {
        Self::new(PdfExportOptions::with_metadata())
    }
}

impl PdfAdapter {
    #[must_use]
    pub fn new(options: PdfExportOptions) -> Self {
        Self {
            descriptor: FormatDescriptor {
                id: FormatId::new(formats::PDF).expect("built-in PDF format id is valid"),
                display_name: "PDF".to_owned(),
                mime_types: vec![PDF_MIME.to_owned()],
                extensions: vec!["pdf".to_owned()],
                can_import: false,
                can_export: true,
                exact_if_unchanged: false,
                preserve_when_safe: false,
            },
            options,
        }
    }
}

struct ResourceMedia<'a>(&'a DocumentResources);

impl PdfMediaSource for ResourceMedia<'_> {
    fn media_bytes(&self, media: &str) -> Option<&[u8]> {
        self.0.get(media)
    }
}

impl FormatExporter for PdfAdapter {
    fn descriptor(&self) -> &FormatDescriptor {
        &self.descriptor
    }

    fn export(&self, request: ExportRequest<'_>) -> Result<ExportArtifact, AdapterError> {
        self.export_with_shaper(request, &ParleyShaper::new())
    }
}

impl PdfAdapter {
    pub fn export_with_shaper(
        &self,
        request: ExportRequest<'_>,
        shaper: &ParleyShaper,
    ) -> Result<ExportArtifact, AdapterError> {
        let media = ResourceMedia(request.resources);
        let export = export_document_with_shaper(request.document, shaper, &media, &self.options)
            .map_err(|error: PdfError| {
            AdapterError::new(format!("PDF export failed: {error}"))
        })?;

        let mut report = CompatibilityReport::default();
        for finding in export.findings {
            report.entries.push(CompatibilityEntry {
                feature: finding.code,
                occurrences: u32::try_from(finding.occurrences).unwrap_or(u32::MAX),
                location: FeatureLocation::default(),
                model_outcome: match finding.severity {
                    PdfSeverity::Note => ModelOutcome::Mapped,
                    PdfSeverity::Degraded => ModelOutcome::Degraded,
                },
                retention_outcome: match finding.severity {
                    PdfSeverity::Note => RetentionOutcome::NotApplicable,
                    PdfSeverity::Degraded => RetentionOutcome::NotRetained,
                },
            });
        }
        report.sort();

        Ok(ExportArtifact {
            bytes: export.bytes,
            report,
            format: FormatProfile {
                format: self.descriptor.id.clone(),
                version: Some(PDF_PROFILE.to_owned()),
            },
            mime_type: PDF_MIME.to_owned(),
            suggested_extension: "pdf".to_owned(),
        })
    }
}

pub fn register_pdf_exporter(registry: &mut FormatRegistry) -> Result<(), IoError> {
    registry.register_exporter(Arc::new(PdfAdapter::default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::io::{
        ExportMode, FormatImporter, ImportRequest, PlainTextAdapter, PlainTextLimits,
    };
    use crate::docs::model::v1::Document;

    fn document(text: &str) -> Document {
        PlainTextAdapter::new(PlainTextLimits::default())
            .import(ImportRequest {
                bytes: text.as_bytes(),
                retain_source: false,
            })
            .expect("import plain text")
            .document
    }

    #[test]
    fn a_preservation_mode_still_produces_a_pdf_rather_than_an_error() {
        let adapter = PdfAdapter::default();
        let document = document("Mode is irrelevant here");
        let resources = DocumentResources::default();
        for mode in [
            ExportMode::Semantic,
            ExportMode::PreserveWhenSafe,
            ExportMode::ExactIfUnchanged,
        ] {
            let artifact = adapter
                .export(ExportRequest {
                    document: &document,
                    resources: &resources,
                    source: None,
                    source_unchanged: true,
                    mode,
                })
                .expect("export");
            assert!(artifact.bytes.starts_with(b"%PDF-"), "{mode:?}");
        }
    }
}

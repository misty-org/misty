use crate::docs::export::{PackageKind, export_package};
use crate::docs::import::RetainedParts;

use crate::docs::io::{
    AdapterError, CompatibilityReport, ExportArtifact, ExportMode, ExportRequest, FormatDescriptor,
    FormatExporter, FormatId, FormatProfile, formats,
};

pub const DOTX_MIME: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template";

#[derive(Clone, Debug)]
pub struct DotxAdapter {
    descriptor: FormatDescriptor,
}

impl Default for DotxAdapter {
    fn default() -> Self {
        Self {
            descriptor: FormatDescriptor {
                id: FormatId::new(formats::DOTX).expect("built-in dotx id is valid"),
                display_name: "Word Template".to_owned(),
                mime_types: vec![DOTX_MIME.to_owned()],
                extensions: vec!["dotx".to_owned()],
                can_import: false,
                can_export: true,
                exact_if_unchanged: false,
                preserve_when_safe: false,
            },
        }
    }
}

impl FormatExporter for DotxAdapter {
    fn descriptor(&self) -> &FormatDescriptor {
        &self.descriptor
    }

    fn export(&self, request: ExportRequest<'_>) -> Result<ExportArtifact, AdapterError> {
        request
            .document
            .validate()
            .map_err(|error| AdapterError::new(format!("normalized model: {error}")))?;
        if request.mode == ExportMode::ExactIfUnchanged {
            return Err(AdapterError::new(
                "a template is written from the model, so there are no retained source bytes \
                 to return exactly; ask for the semantic mode",
            ));
        }
        let exported = export_package(
            request.document,
            request.resources.as_map(),
            &RetainedParts::default(),
            PackageKind::Template,
        )
        .map_err(|error| AdapterError::new(format!("template writer: {error}")))?;

        let mut report = crate::docs::io::docx::convert_export_report(&exported.report);
        if request.source.is_some() {
            report.entries.push(crate::docs::io::CompatibilityEntry {
                feature: "dotx.export.retained_parts".to_owned(),
                occurrences: 1,
                location: crate::docs::io::FeatureLocation {
                    local_name: Some("dotx.export.retained_parts".to_owned()),
                    ..crate::docs::io::FeatureLocation::default()
                },
                model_outcome: crate::docs::io::ModelOutcome::Omitted,
                retention_outcome: crate::docs::io::RetentionOutcome::NotRetained,
            });
        }
        report.sort();
        let report: CompatibilityReport = report;

        Ok(ExportArtifact {
            bytes: exported.bytes,
            report,
            format: FormatProfile {
                format: self.descriptor.id.clone(),
                version: Some("ecma-376".to_owned()),
            },
            mime_type: DOTX_MIME.to_owned(),
            suggested_extension: "dotx".to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::io::DocumentResources;
    use crate::docs::model::v1::Document;
    use std::collections::BTreeMap;

    const DOCUMENT_CT: &str =
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
    const TEMPLATE_CT: &str =
        "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";

    fn document() -> Document {
        crate::docs::import::import_main_document_xml(
            b"<w:document xmlns:w=\"urn:w\"><w:body><w:p><w:r><w:t>House style</w:t></w:r>\
              </w:p></w:body></w:document>",
            Default::default(),
        )
        .expect("the body imports")
        .document
    }

    fn content_types(bytes: &[u8]) -> String {
        let mut archive =
            zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("the package is a ZIP");
        let mut part = archive
            .by_name("[Content_Types].xml")
            .expect("every OPC package has one");
        let mut text = String::new();
        std::io::Read::read_to_string(&mut part, &mut text).expect("content types are UTF-8");
        text
    }

    fn export(mode: ExportMode) -> Result<ExportArtifact, AdapterError> {
        let source = document();
        let resources = DocumentResources::default();
        DotxAdapter::default().export(ExportRequest {
            document: &source,
            resources: &resources,
            source: None,
            source_unchanged: false,
            mode,
        })
    }

    #[test]
    fn a_template_declares_the_template_main_part_and_a_document_does_not() {
        let template = export(ExportMode::Semantic).expect("template export");
        let types = content_types(&template.bytes);
        assert!(types.contains(TEMPLATE_CT), "{types}");
        assert!(
            !types.contains(DOCUMENT_CT),
            "a template must not also declare the document type: {types}"
        );
        assert_eq!(template.mime_type, DOTX_MIME);
        assert_eq!(template.suggested_extension, "dotx");
    }

    #[test]
    fn the_document_writer_is_unchanged_by_the_template_one_existing() {
        let source = document();
        let media = BTreeMap::new();
        let docx = crate::docs::export::export_document(&source, &media).expect("docx export");
        let types = content_types(&docx.bytes);
        assert!(types.contains(DOCUMENT_CT), "{types}");
        assert!(!types.contains(TEMPLATE_CT), "{types}");
    }

    #[test]
    fn a_template_carries_the_same_body_as_the_document() {
        let source = document();
        let media = BTreeMap::new();
        let docx = crate::docs::export::export_document(&source, &media).expect("docx export");
        let template = export(ExportMode::Semantic).expect("template export");
        let mut docx_zip =
            zip::ZipArchive::new(std::io::Cursor::new(&docx.bytes)).expect("docx is a ZIP");
        let mut template_zip =
            zip::ZipArchive::new(std::io::Cursor::new(&template.bytes)).expect("dotx is a ZIP");
        let mut left = Vec::new();
        let mut right = Vec::new();
        std::io::Read::read_to_end(
            &mut docx_zip.by_name("word/document.xml").expect("main part"),
            &mut left,
        )
        .expect("read");
        std::io::Read::read_to_end(
            &mut template_zip
                .by_name("word/document.xml")
                .expect("main part"),
            &mut right,
        )
        .expect("read");
        assert_eq!(left, right, "only the content type differs");
    }

    #[test]
    fn the_exact_mode_is_refused_with_a_sentence() {
        let error = export(ExportMode::ExactIfUnchanged).expect_err("no source bytes exist");
        assert!(
            format!("{error}").contains("no retained source bytes"),
            "{error}"
        );
    }
}

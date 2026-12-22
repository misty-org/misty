// SPDX-License-Identifier: Apache-2.0

//! [`Document`]: create and save.

use std::fmt;

use misty_docs_io::{
    CompatibilityReport, DetectionRequest, ExportMode, ExportRequest, FormatId, FormatRegistry,
    FormatSelection, ImportArtifact, PlainTextLimits, builtin_registry_with_limits, formats,
};

use crate::blank::blank_docx;

/// Why a document could not be created or saved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error(String);

impl Error {
    fn new(step: &str, cause: impl fmt::Display) -> Self {
        Self(format!("{step}: {cause}"))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// A document format this crate saves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    /// Office Open XML word processing (`.docx`).
    Docx,
}

/// How a save treats what the engine kept from the source file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveMode {
    /// Regenerate from the model alone.
    Semantic,
}

/// The input ceilings the editor admits: a large DOCX is large because of its
/// pictures.
fn package_limits() -> misty_docs_ooxml::PackageLimits {
    misty_docs_ooxml::PackageLimits {
        max_input_bytes: 200 * 1024 * 1024,
        max_total_expanded_bytes: 512 * 1024 * 1024,
        max_single_expanded_bytes: 200 * 1024 * 1024,
        ..misty_docs_ooxml::PackageLimits::default()
    }
}

fn registry() -> FormatRegistry {
    builtin_registry_with_limits(package_limits(), PlainTextLimits::default())
}

fn docx() -> Result<FormatId, Error> {
    FormatId::new(formats::DOCX).map_err(|e| Error::new("open", e))
}

/// An open document.
pub struct Document(ImportArtifact);

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document").finish_non_exhaustive()
    }
}

impl Document {
    /// A new, empty document: one A4 section, Word's built-in styles, Calibri
    /// 11 pt.
    ///
    /// # Errors
    ///
    /// Never in practice; the blank package is this crate's own.
    pub fn create() -> Result<Self, Error> {
        let bytes = blank_docx().map_err(|e| Error::new("build", e))?;
        registry()
            .import(
                DetectionRequest {
                    bytes: &bytes,
                    selection: FormatSelection::Explicit(docx()?),
                    file_name_hint: None,
                    mime_hint: None,
                },
                true,
            )
            .map(Self)
            .map_err(|e| Error::new("open", e))
    }

    /// Saves to `format`, with the writer's compatibility report.
    ///
    /// # Errors
    ///
    /// When the writer fails.
    pub fn save(
        &self,
        format: Format,
        mode: SaveMode,
    ) -> Result<(Vec<u8>, CompatibilityReport), Error> {
        let id = match format {
            Format::Docx => docx()?,
        };
        let artifact = registry()
            .export(
                &id,
                ExportRequest {
                    document: &self.0.document,
                    resources: &self.0.resources,
                    source: Some(&self.0.source),
                    source_unchanged: true,
                    mode: match mode {
                        SaveMode::Semantic => ExportMode::Semantic,
                    },
                },
            )
            .map_err(|e| Error::new("save", e))?;
        Ok((artifact.bytes, artifact.report))
    }
}

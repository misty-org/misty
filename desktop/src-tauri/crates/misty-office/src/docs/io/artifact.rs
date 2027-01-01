use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;

use crate::docs::model::v1::Document;

use crate::docs::io::{CompatibilityReport, FormatId, RecoveryReport};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FormatProfile {
    pub format: FormatId,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DocumentResources {
    bytes: BTreeMap<String, Vec<u8>>,
}

impl DocumentResources {
    pub fn insert(&mut self, id: String, bytes: Vec<u8>) -> Option<Vec<u8>> {
        self.bytes.insert(id, bytes)
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&[u8]> {
        self.bytes.get(id).map(Vec::as_slice)
    }

    #[must_use]
    pub fn as_map(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.bytes
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

trait EnvelopeState: Any + Send + Sync + fmt::Debug {
    fn as_any(&self) -> &dyn Any;
}

impl<T> EnvelopeState for T
where
    T: Any + Send + Sync + fmt::Debug,
{
    fn as_any(&self) -> &dyn Any {
        self
    }
}

pub struct SourceEnvelope {
    format: FormatId,
    adapter_version: String,
    state: Box<dyn EnvelopeState>,
}

impl SourceEnvelope {
    pub(crate) fn new<T>(format: FormatId, adapter_version: String, state: T) -> Self
    where
        T: Any + Send + Sync + fmt::Debug,
    {
        Self {
            format,
            adapter_version,
            state: Box::new(state),
        }
    }

    #[must_use]
    pub fn format(&self) -> &FormatId {
        &self.format
    }

    pub(crate) fn state<T: Any>(&self) -> Option<&T> {
        self.state.as_ref().as_any().downcast_ref()
    }
}

impl fmt::Debug for SourceEnvelope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SourceEnvelope")
            .field("format", &self.format)
            .field("adapter_version", &self.adapter_version)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct ImportArtifact {
    pub document: Document,
    pub resources: DocumentResources,
    pub source: SourceEnvelope,
    pub report: CompatibilityReport,
    pub recovery: RecoveryReport,
    pub format: FormatProfile,
}

#[derive(Clone, Copy, Debug)]
pub struct ImportRequest<'a> {
    pub bytes: &'a [u8],
    pub retain_source: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportMode {
    Semantic,
    PreserveWhenSafe,
    ExactIfUnchanged,
}

#[derive(Debug)]
pub struct ExportRequest<'a> {
    pub document: &'a Document,
    pub resources: &'a DocumentResources,
    pub source: Option<&'a SourceEnvelope>,
    pub source_unchanged: bool,
    pub mode: ExportMode,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExportArtifact {
    pub bytes: Vec<u8>,
    pub report: CompatibilityReport,
    pub format: FormatProfile,
    pub mime_type: String,
    pub suggested_extension: String,
}

use std::error::Error;
use std::fmt;

use crate::docs::io::FormatId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdapterError {
    message: String,
}

impl AdapterError {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        let mut message = message.into();
        message.truncate(512);
        Self { message }
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for AdapterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for AdapterError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IoError {
    DuplicateAdapter {
        format: FormatId,
        capability: &'static str,
    },
    DescriptorConflict {
        format: FormatId,
    },
    UnsupportedFormat {
        requested: Option<FormatId>,
    },
    AmbiguousFormat {
        candidates: Vec<FormatId>,
    },
    ImportFailed {
        format: FormatId,
        source: AdapterError,
    },
    ExportFailed {
        format: FormatId,
        source: AdapterError,
    },
}

impl fmt::Display for IoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateAdapter { format, capability } => {
                write!(formatter, "duplicate {capability} adapter for {format}")
            }
            Self::DescriptorConflict { format } => {
                write!(formatter, "conflicting descriptors for {format}")
            }
            Self::UnsupportedFormat {
                requested: Some(format),
            } => {
                write!(formatter, "unsupported document format {format}")
            }
            Self::UnsupportedFormat { requested: None } => {
                formatter.write_str("document format could not be detected")
            }
            Self::AmbiguousFormat { candidates } => write!(
                formatter,
                "document format is ambiguous between {} adapters",
                candidates.len()
            ),
            Self::ImportFailed { format, source } => {
                write!(formatter, "{format} import failed: {source}")
            }
            Self::ExportFailed { format, source } => {
                write!(formatter, "{format} export failed: {source}")
            }
        }
    }
}

impl Error for IoError {}

use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PackageError {
    InvalidLimitConfiguration {
        limit: &'static str,
        value: u64,
        hard_ceiling: u64,
    },
    LimitExceeded {
        limit: &'static str,
        observed: u64,
        allowed: u64,
    },
    MalformedArchive,
    Cancelled,
    UnsafePartName,
    DuplicatePart,
    EncryptedEntry,
    UnsupportedCompression,
    OverlappingEntries,
    SpecialEntry,
    MacroPart,
    MissingRequiredPart {
        part: &'static str,
    },
    MalformedPackageXml {
        part: &'static str,
    },
    MissingMainDocument,
    AmbiguousMainDocument,
    UnsupportedMainDocumentType,
    PartNotFound,
    PartReadFailed,
}

impl fmt::Display for PackageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLimitConfiguration {
                limit,
                value,
                hard_ceiling,
            } => write!(
                formatter,
                "package limit {limit} value {value} exceeds hard ceiling {hard_ceiling}"
            ),
            Self::LimitExceeded {
                limit,
                observed,
                allowed,
            } => write!(
                formatter,
                "package limit {limit} exceeded: observed {observed}, allowed {allowed}"
            ),
            Self::MalformedArchive => formatter.write_str("DOCX ZIP structure is malformed"),
            Self::Cancelled => formatter.write_str("DOCX package operation was cancelled"),
            Self::UnsafePartName => formatter.write_str("DOCX package part name is unsafe"),
            Self::DuplicatePart => formatter.write_str("DOCX package contains a duplicate part"),
            Self::EncryptedEntry => formatter.write_str("encrypted DOCX entries are unsupported"),
            Self::UnsupportedCompression => {
                formatter.write_str("DOCX entry compression method is unsupported")
            }
            Self::OverlappingEntries => formatter.write_str("DOCX ZIP entry data ranges overlap"),
            Self::SpecialEntry => {
                formatter.write_str("DOCX package contains a special filesystem entry")
            }
            Self::MacroPart => formatter.write_str("DOCX macro project parts are unsupported"),
            Self::MissingRequiredPart { part } => {
                write!(formatter, "DOCX package is missing required part {part}")
            }
            Self::MalformedPackageXml { part } => {
                write!(formatter, "DOCX package metadata part {part} is malformed")
            }
            Self::MissingMainDocument => {
                formatter.write_str("DOCX package has no resolvable main document relationship")
            }
            Self::AmbiguousMainDocument => {
                formatter.write_str("DOCX package declares more than one main document")
            }
            Self::UnsupportedMainDocumentType => {
                formatter.write_str("DOCX main document content type is unsupported")
            }
            Self::PartNotFound => formatter.write_str("DOCX package part was not found"),
            Self::PartReadFailed => {
                formatter.write_str("DOCX package part could not be fully verified")
            }
        }
    }
}

impl PackageError {
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::InvalidLimitConfiguration { .. } => {
                "This application asked for a limit the document engine does not allow. This \
                 is a configuration problem, not a problem with the file."
                    .to_owned()
            }
            Self::LimitExceeded { limit, .. } => format!(
                "This file is too large to open safely: it exceeds the limit on {limit}. The \
                 limit protects against a file that would expand without bound once opened."
            ),
            Self::MalformedArchive => {
                "This file is not a readable document package. Enough of its structure is \
                 missing that no part of it could be found — it may be a different kind of \
                 file, or damaged beyond the point where anything is recoverable."
                    .to_owned()
            }
            Self::Cancelled => "Opening this file was cancelled.".to_owned(),
            Self::UnsafePartName => {
                "This file names one of its parts in a way that would write outside the \
                 document when unpacked. It was not opened, because that is how a document \
                 is used to reach the rest of your computer."
                    .to_owned()
            }
            Self::DuplicatePart => {
                "This file contains the same part twice, so there is no way to tell which \
                 copy is the document. It was not opened, because picking one could show you \
                 content the file does not actually hold."
                    .to_owned()
            }
            Self::EncryptedEntry => {
                "This document is encrypted. Opening it needs the password it was encrypted \
                 with; nothing is damaged, and removing the password in the application that \
                 set it will make the file readable here."
                    .to_owned()
            }
            Self::UnsupportedCompression => {
                "This file compresses its contents in a way this engine does not read. \
                 Re-saving it from the application that produced it will usually fix that."
                    .to_owned()
            }
            Self::OverlappingEntries => {
                "The parts of this file overlap one another, which no genuine document does. \
                 It was not opened, because the overlap can be used to make two readers see \
                 two different documents in one file."
                    .to_owned()
            }
            Self::SpecialEntry => {
                "This file contains a link to somewhere else on the filesystem rather than a \
                 document part. It was not opened, because following it would read a file \
                 you did not choose."
                    .to_owned()
            }
            Self::MacroPart => {
                "This document carries macros (a .docm file). Macro-bearing documents are \
                 not opened here. Saving it as a .docx from Word drops the macros and makes \
                 it readable."
                    .to_owned()
            }
            Self::MissingRequiredPart { part } => {
                format!("This file is missing the part that holds {part}.")
            }
            Self::MalformedPackageXml { part } => {
                format!("This file's {part} is damaged beyond reading.")
            }
            Self::MissingMainDocument => {
                "This file does not contain a Word document. It is a package of some kind, \
                 but nothing in it is document text — it may be a spreadsheet, a \
                 presentation, or another format saved with the wrong name."
                    .to_owned()
            }
            Self::AmbiguousMainDocument => {
                "This file names more than one main document, so there is no way to tell \
                 which is meant."
                    .to_owned()
            }
            Self::UnsupportedMainDocumentType => {
                "This file's main part is not a Word document.".to_owned()
            }
            Self::PartNotFound => "A part this document refers to is not in the file.".to_owned(),
            Self::PartReadFailed => {
                "A part of this document could not be unpacked; its compressed data does not \
                 match what the file says it should be."
                    .to_owned()
            }
        }
    }
}

impl Error for PackageError {}

impl From<crate::docs::package::PackageError> for PackageError {
    fn from(error: crate::docs::package::PackageError) -> Self {
        match error {
            crate::docs::package::PackageError::InvalidLimitConfiguration {
                limit,
                value,
                hard_ceiling,
            } => Self::InvalidLimitConfiguration {
                limit,
                value,
                hard_ceiling,
            },
            crate::docs::package::PackageError::LimitExceeded {
                limit,
                observed,
                allowed,
            } => Self::LimitExceeded {
                limit,
                observed,
                allowed,
            },
            crate::docs::package::PackageError::MalformedArchive => Self::MalformedArchive,
            crate::docs::package::PackageError::Cancelled => Self::Cancelled,
            crate::docs::package::PackageError::UnsafePartName => Self::UnsafePartName,
            crate::docs::package::PackageError::DuplicatePart => Self::DuplicatePart,
            crate::docs::package::PackageError::EncryptedEntry => Self::EncryptedEntry,
            crate::docs::package::PackageError::UnsupportedCompression => {
                Self::UnsupportedCompression
            }
            crate::docs::package::PackageError::OverlappingEntries => Self::OverlappingEntries,
            crate::docs::package::PackageError::SpecialEntry => Self::SpecialEntry,
            crate::docs::package::PackageError::PartNotFound => Self::PartNotFound,
            crate::docs::package::PackageError::PartReadFailed => Self::PartReadFailed,
        }
    }
}

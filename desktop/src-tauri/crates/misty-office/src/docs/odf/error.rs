use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OdfError {
    Package(crate::docs::package::PackageError),
    InvalidLimitConfiguration {
        limit: &'static str,
        value: usize,
        hard_ceiling: usize,
    },
    LimitExceeded {
        limit: &'static str,
        observed: usize,
        allowed: usize,
    },
    Cancelled,
    MissingRequiredPart {
        part: &'static str,
    },
    InvalidMimetype,
    MimetypeNotFirst,
    MimetypeCompressed,
    MimetypeExtraField,
    MalformedManifest,
    UnsupportedVersion,
    ManifestMismatch,
    EncryptedDocument,
    ActiveContent,
    MalformedContent,
    UnsupportedDocumentKind,
    InvalidModel,
    InvalidXmlCharacter,
    SerializationFailed,
    PartNotFound,
    PartReadFailed,
}

impl fmt::Display for OdfError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Package(error) => write!(formatter, "ODF package admission failed: {error}"),
            Self::InvalidLimitConfiguration {
                limit,
                value,
                hard_ceiling,
            } => write!(
                formatter,
                "ODF limit {limit} value {value} exceeds hard ceiling {hard_ceiling}"
            ),
            Self::LimitExceeded {
                limit,
                observed,
                allowed,
            } => write!(
                formatter,
                "ODF limit {limit} exceeded: observed {observed}, allowed {allowed}"
            ),
            Self::Cancelled => formatter.write_str("ODF operation was cancelled"),
            Self::MissingRequiredPart { part } => {
                write!(formatter, "ODF package is missing required part {part}")
            }
            Self::InvalidMimetype => formatter.write_str("ODF mimetype is not OpenDocument Text"),
            Self::MimetypeNotFirst => {
                formatter.write_str("ODF mimetype is not the first ZIP entry")
            }
            Self::MimetypeCompressed => formatter.write_str("ODF mimetype is compressed"),
            Self::MimetypeExtraField => {
                formatter.write_str("ODF mimetype local header contains an extra field")
            }
            Self::MalformedManifest => formatter.write_str("ODF package manifest is malformed"),
            Self::UnsupportedVersion => formatter.write_str("ODF version is unsupported"),
            Self::ManifestMismatch => {
                formatter.write_str("ODF package manifest does not match admitted parts")
            }
            Self::EncryptedDocument => {
                formatter.write_str("encrypted ODF documents are unsupported")
            }
            Self::ActiveContent => formatter.write_str("ODF active content is blocked by policy"),
            Self::MalformedContent => formatter.write_str("ODF document content is malformed"),
            Self::UnsupportedDocumentKind => {
                formatter.write_str("ODF document kind is not supported")
            }
            Self::InvalidModel => {
                formatter.write_str("ODF content does not form a valid normalized document")
            }
            Self::InvalidXmlCharacter => {
                formatter.write_str("normalized text contains an invalid XML character")
            }
            Self::SerializationFailed => formatter.write_str("ODT serialization failed"),
            Self::PartNotFound => formatter.write_str("ODF package part was not found"),
            Self::PartReadFailed => formatter.write_str("ODF package part could not be verified"),
        }
    }
}

impl Error for OdfError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Package(error) => Some(error),
            _ => None,
        }
    }
}

impl From<crate::docs::package::PackageError> for OdfError {
    fn from(error: crate::docs::package::PackageError) -> Self {
        match error {
            crate::docs::package::PackageError::Cancelled => Self::Cancelled,
            crate::docs::package::PackageError::PartNotFound => Self::PartNotFound,
            crate::docs::package::PackageError::PartReadFailed => Self::PartReadFailed,
            error => Self::Package(error),
        }
    }
}

use core::fmt;

use crate::slides::package::PackageError;

#[derive(Debug)]
#[non_exhaustive]
pub enum OoxmlError {
    Package(PackageError),
    MalformedXml { part: String, reason: &'static str },
    DoctypeRefused { part: String },
    XmlTooLarge { part: String, limit: usize },
    TooManyElements { part: String, limit: usize },
    TooDeep { part: String, limit: usize },
    TooManyAttributes { part: String, limit: usize },
    TooManyRelationships { limit: usize },
    TooManyContentTypes { limit: usize },
    MissingPart { name: String },
    NotAPresentation { part: String },
    CompoundFile,
    MustUnderstand { part: String },
}

impl OoxmlError {
    pub fn code(&self) -> &'static str {
        match self {
            OoxmlError::Package(err) => err.code(),
            OoxmlError::TooManyElements { .. } => "SLIDES-XML-0001",
            OoxmlError::TooDeep { .. } => "SLIDES-XML-0002",
            OoxmlError::TooManyAttributes { .. } => "SLIDES-XML-0003",
            OoxmlError::MalformedXml { .. } => "SLIDES-XML-0004",
            OoxmlError::DoctypeRefused { .. } => "SLIDES-XML-0005",
            OoxmlError::XmlTooLarge { .. } => "SLIDES-XML-0006",
            OoxmlError::MissingPart { .. } => "SLIDES-OPC-0001",
            OoxmlError::TooManyRelationships { .. } => "SLIDES-OPC-0002",
            OoxmlError::TooManyContentTypes { .. } => "SLIDES-OPC-0003",
            OoxmlError::NotAPresentation { .. } => "SLIDES-OPC-0004",
            OoxmlError::CompoundFile => "SLIDES-OPC-0005",
            OoxmlError::MustUnderstand { .. } => "SLIDES-MCE-0001",
        }
    }
}

impl fmt::Display for OoxmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] ", self.code())?;
        match self {
            OoxmlError::Package(err) => write!(f, "{err}"),
            OoxmlError::MalformedXml { part, reason } => {
                write!(f, "malformed XML in {part:?}: {reason}")
            }
            OoxmlError::DoctypeRefused { part } => write!(f, "document type refused in {part:?}"),
            OoxmlError::XmlTooLarge { part, limit } => {
                write!(f, "{part:?} exceeds the XML size limit {limit}")
            }
            OoxmlError::TooManyElements { part, limit } => {
                write!(f, "{part:?} exceeds the element limit {limit}")
            }
            OoxmlError::TooDeep { part, limit } => {
                write!(f, "{part:?} exceeds the depth limit {limit}")
            }
            OoxmlError::TooManyAttributes { part, limit } => {
                write!(
                    f,
                    "{part:?} exceeds the per-element attribute limit {limit}"
                )
            }
            OoxmlError::TooManyRelationships { limit } => {
                write!(f, "relationship count exceeds limit {limit}")
            }
            OoxmlError::TooManyContentTypes { limit } => {
                write!(f, "content type count exceeds limit {limit}")
            }
            OoxmlError::MissingPart { name } => write!(f, "required part missing: {name:?}"),
            OoxmlError::NotAPresentation { part } => {
                write!(f, "main part {part:?} is not a presentation")
            }
            OoxmlError::CompoundFile => {
                write!(
                    f,
                    "a Compound File: legacy .ppt, or encrypted or rights-protected"
                )
            }
            OoxmlError::MustUnderstand { part } => {
                write!(f, "{part:?} requires a namespace that is not understood")
            }
        }
    }
}

impl std::error::Error for OoxmlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            OoxmlError::Package(err) => Some(err),
            _ => None,
        }
    }
}

impl From<PackageError> for OoxmlError {
    fn from(err: PackageError) -> Self {
        OoxmlError::Package(err)
    }
}

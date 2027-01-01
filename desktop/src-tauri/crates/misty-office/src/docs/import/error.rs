use std::error::Error;
use std::fmt;

use crate::docs::model::ModelError;
use crate::docs::ooxml::PackageError;

use crate::docs::import::report::DispositionViolation;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ImportError {
    InvalidConfig,
    Package(PackageError),
    MalformedXml,
    LimitExceeded { limit: &'static str },
    Model(ModelError),
    Disposition(DispositionViolation),
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig => {
                formatter.write_str("import configuration exceeds a hard ceiling")
            }
            Self::Package(error) => write!(formatter, "package error: {error}"),
            Self::MalformedXml => formatter.write_str("document XML is malformed"),
            Self::LimitExceeded { limit } => write!(formatter, "import limit {limit} exceeded"),
            Self::Model(error) => write!(formatter, "imported model is invalid: {error}"),
            Self::Disposition(violation) => {
                write!(formatter, "disposition contract violated: {violation}")
            }
        }
    }
}

impl ImportError {
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::InvalidConfig => {
                "This application asked for a limit the document engine does not allow. This \
                 is a configuration problem, not a problem with the file."
                    .to_owned()
            }
            Self::Package(error) => error.summary(),
            Self::MalformedXml => "This document's text is damaged beyond reading.".to_owned(),
            Self::LimitExceeded { limit } => format!(
                "This document is too large to open safely: it exceeds the limit on {limit}. \
                 The limit protects against a file that would expand without bound once \
                 opened."
            ),
            Self::Model(_) | Self::Disposition(_) => {
                "This document could not be opened because of a fault in the document \
                 engine rather than in the file. The file itself is most likely fine."
                    .to_owned()
            }
        }
    }
}

impl Error for ImportError {}

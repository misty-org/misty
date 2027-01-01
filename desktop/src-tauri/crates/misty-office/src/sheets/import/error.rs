use core::fmt;

use crate::sheets::model::ModelError;
use crate::sheets::ooxml::OoxmlError;

#[derive(Debug)]
#[non_exhaustive]
pub enum ImportError {
    Ooxml(OoxmlError),
    Model(ModelError),
    MissingPart { name: String },
    OverBudget { what: Overrun, limit: usize },
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overrun {
    PopulatedCells,
    SharedStrings,
    DefinedNames,
    MergedRanges,
}

impl Overrun {
    pub fn code(self) -> &'static str {
        match self {
            Overrun::PopulatedCells => "SHEETS-IMP-0003",
            Overrun::SharedStrings => "SHEETS-IMP-0004",
            Overrun::DefinedNames => "SHEETS-IMP-0005",
            Overrun::MergedRanges => "SHEETS-IMP-0006",
        }
    }

    pub fn what(self) -> &'static str {
        match self {
            Overrun::PopulatedCells => "populated cells",
            Overrun::SharedStrings => "shared strings",
            Overrun::DefinedNames => "defined names",
            Overrun::MergedRanges => "merged ranges",
        }
    }
}

impl ImportError {
    pub fn code(&self) -> &'static str {
        match self {
            ImportError::Ooxml(err) => err.code(),
            ImportError::Model(err) => err.code(),
            ImportError::MissingPart { .. } => "SHEETS-IMP-0001",
            ImportError::OverBudget { what, .. } => what.code(),
            ImportError::Cancelled => "SHEETS-IMP-0007",
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::Ooxml(err) => write!(f, "{err}"),
            ImportError::Model(err) => write!(f, "{err}"),
            ImportError::MissingPart { name } => {
                write!(f, "[SHEETS-IMP-0001] required part missing: {name:?}")
            }
            ImportError::Cancelled => {
                f.write_str("[SHEETS-IMP-0007] this import was cancelled before it finished")
            }
            ImportError::OverBudget { what, limit } => write!(
                f,
                "[{}] this document has more {} than one document may have (limit {limit}); \
                 it was refused rather than partly loaded",
                what.code(),
                what.what(),
            ),
        }
    }
}

impl std::error::Error for ImportError {}

impl From<OoxmlError> for ImportError {
    fn from(err: OoxmlError) -> Self {
        ImportError::Ooxml(err)
    }
}

impl From<ModelError> for ImportError {
    fn from(err: ModelError) -> Self {
        ImportError::Model(err)
    }
}

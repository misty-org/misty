use std::fmt;

use crate::slides::ooxml::OoxmlError;

use super::preflight::Violation;
use crate::slides::export::properties::ExportError;
use crate::slides::export::slide::SlideExportError;

#[derive(Debug)]
#[non_exhaustive]
pub enum WriterError {
    Export(ExportError),
    Slide(SlideExportError),
    Ooxml(OoxmlError),
    Preflight {
        violations: Vec<Violation>,
    },
    VbaNeedsConfirmation {
        part: String,
    },
    FormatPair {
        open: &'static str,
        save: &'static str,
        why: &'static str,
    },
    SignatureNeedsAcknowledgement {
        part: String,
    },
    Blocked {
        construct: &'static str,
        part: String,
    },
    BadOperation {
        what: &'static str,
        subject: String,
    },
    TooLarge {
        what: &'static str,
        limit: u64,
    },
    Exhausted {
        what: &'static str,
    },
    Emission {
        rule: &'static str,
        part: String,
    },
}

impl WriterError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Export(err) => err.code(),
            Self::Slide(err) => err.code(),
            Self::Ooxml(err) => err.code(),
            Self::Preflight { .. } => "SLIDES-SAV-0012",
            Self::VbaNeedsConfirmation { .. } => "SLIDES-SAV-0003",
            Self::FormatPair { .. } => "SLIDES-SAV-0013",
            Self::SignatureNeedsAcknowledgement { .. } => "SLIDES-SAV-0015",
            Self::Blocked { .. } => "SLIDES-SAV-0009",
            Self::BadOperation { .. } => "SLIDES-SAV-0017",
            Self::TooLarge { .. } => "SLIDES-SAV-0018",
            Self::Exhausted { .. } => "SLIDES-SAV-0019",
            Self::Emission { .. } => "SLIDES-SAV-0020",
        }
    }
}

impl fmt::Display for WriterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::Export(err) => write!(f, "{err}"),
            Self::Slide(err) => write!(f, "{err}"),
            Self::Ooxml(err) => write!(f, "{err}"),
            Self::Preflight { violations } => {
                write!(
                    f,
                    "[{code}] save refused, new violations: {}",
                    violations.len()
                )?;
                for v in violations.iter().take(8) {
                    write!(f, "; {} on {:?} ({})", v.rule, v.part, v.detail)?;
                }
                Ok(())
            }
            Self::VbaNeedsConfirmation { part } => {
                write!(f, "[{code}] {part:?}: dropping VBA needs confirmation")
            }
            Self::FormatPair { open, save, why } => {
                write!(f, "[{code}] .{open} to .{save}: {why}")
            }
            Self::SignatureNeedsAcknowledgement { part } => {
                write!(
                    f,
                    "[{code}] {part:?}: editing removes the signatures, unacknowledged"
                )
            }
            Self::Blocked { construct, part } => {
                write!(f, "[{code}] {part:?}: blocked on {construct}")
            }
            Self::BadOperation { what, subject } => write!(f, "[{code}] {subject:?}: {what}"),
            Self::TooLarge { what, limit } => {
                write!(f, "[{code}] {what} over its limit of {limit}")
            }
            Self::Exhausted { what } => write!(f, "[{code}] no {what} left"),
            Self::Emission { rule, part } => {
                write!(f, "[{code}] {rule} failed after writing {part:?}")
            }
        }
    }
}

impl std::error::Error for WriterError {}

impl From<OoxmlError> for WriterError {
    fn from(err: OoxmlError) -> Self {
        Self::Ooxml(err)
    }
}

impl From<ExportError> for WriterError {
    fn from(err: ExportError) -> Self {
        Self::Export(err)
    }
}

impl From<SlideExportError> for WriterError {
    fn from(err: SlideExportError) -> Self {
        Self::Slide(err)
    }
}

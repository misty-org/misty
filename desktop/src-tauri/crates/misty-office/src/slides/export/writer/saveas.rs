use crate::slides::ooxml::{OoxmlLimits, PresentationPackage};

use super::draft::WriterOutcome;
use super::error::WriterError;
use super::ops::Op;
use super::plan::SavePlan;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileFormat {
    Pptx,
    Pptm,
    Ppsx,
    Ppsm,
    Potx,
    Potm,
    Thmx,
    Ppam,
    Odp,
    Pdf,
    Ppt,
}

impl FileFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Pptx => "pptx",
            Self::Pptm => "pptm",
            Self::Ppsx => "ppsx",
            Self::Ppsm => "ppsm",
            Self::Potx => "potx",
            Self::Potm => "potm",
            Self::Thmx => "thmx",
            Self::Ppam => "ppam",
            Self::Odp => "odp",
            Self::Pdf => "pdf",
            Self::Ppt => "ppt",
        }
    }

    fn is_macro_type(self) -> bool {
        matches!(self, Self::Pptm | Self::Ppsm | Self::Potm)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveAsCell {
    Same,
    Retype,
    RetypeKeepVba,
    RetypeDropVba,
    NewFromTheme,
    Convert,
    ConvertDropVba,
    Render,
    Refused,
}

impl SaveAsCell {
    /// The short code for this cell.
    pub fn code(self) -> &'static str {
        match self {
            Self::Same => "=",
            Self::Retype => "T",
            Self::RetypeKeepVba => "K",
            Self::RetypeDropVba => "V",
            Self::NewFromTheme => "N",
            Self::Convert => "C",
            Self::ConvertDropVba => "CV",
            Self::Render => "R",
            Self::Refused => "X",
        }
    }
}

pub fn save_as_cell(open: FileFormat, save: FileFormat) -> SaveAsCell {
    use FileFormat as F;
    use SaveAsCell as C;
    if open == save {
        return if matches!(open, F::Pdf | F::Ppt) {
            C::Refused
        } else {
            C::Same
        };
    }
    let package_row = !matches!(open, F::Thmx | F::Ppam | F::Odp | F::Pdf | F::Ppt);
    let package_column = !matches!(save, F::Thmx | F::Ppam | F::Odp | F::Pdf | F::Ppt);
    match (open, save) {
        (F::Pdf, _) | (F::Ppam, _) | (_, F::Thmx | F::Ppam | F::Ppt) => C::Refused,
        (_, F::Pdf) => C::Render,
        (F::Pptm | F::Ppsm | F::Potm, F::Odp) => C::ConvertDropVba,
        (_, F::Odp) => C::Convert,
        (F::Thmx, _) => C::NewFromTheme,
        (F::Odp, _) => C::Convert,
        (F::Ppt, _) if save.is_macro_type() => C::Refused,
        (F::Ppt, _) => C::Convert,
        _ if package_row && package_column => {
            if !open.is_macro_type() {
                C::Retype
            } else if save.is_macro_type() {
                C::RetypeKeepVba
            } else {
                C::RetypeDropVba
            }
        }
        _ => C::Refused,
    }
}

fn has_vba(package: &PresentationPackage) -> bool {
    package
        .relationships_of(package.main_part())
        .iter()
        .any(|r| r.rel_type.ends_with("/vbaProject"))
}

pub fn save_as(
    input: &[u8],
    open: FileFormat,
    save: FileFormat,
    plan: SavePlan<'_>,
    confirm_vba_drop: bool,
    limits: OoxmlLimits,
) -> Result<WriterOutcome, WriterError> {
    let refused = |why: &'static str| WriterError::FormatPair {
        open: open.extension(),
        save: save.extension(),
        why,
    };
    match save_as_cell(open, save) {
        SaveAsCell::Refused => Err(refused("this pair is not offered")),
        SaveAsCell::NewFromTheme => Err(refused("making a deck from a theme isn't supported yet")),
        SaveAsCell::Convert | SaveAsCell::ConvertDropVba if open == FileFormat::Ppt => {
            match PresentationPackage::open(input.to_vec(), limits) {
                Err(err) => Err(err.into()),
                Ok(_) => Err(refused("this conversion isn't supported yet")),
            }
        }
        SaveAsCell::Convert | SaveAsCell::ConvertDropVba => {
            Err(refused("this conversion isn't supported yet"))
        }
        SaveAsCell::Render => Err(refused("rendering isn't supported yet")),
        SaveAsCell::Same if plan.is_unchanged() => Ok(WriterOutcome::unedited(input.to_vec())),
        SaveAsCell::Same => {
            if matches!(open, FileFormat::Thmx | FileFormat::Ppam | FileFormat::Odp) {
                return Err(WriterError::Blocked {
                    construct: "a format this writer does not edit",
                    part: open.extension().to_owned(),
                });
            }
            let mut package = PresentationPackage::open(input.to_vec(), limits)?;
            plan.save(&mut package)
        }
        SaveAsCell::Retype | SaveAsCell::RetypeKeepVba | SaveAsCell::RetypeDropVba => {
            let mut package = PresentationPackage::open(input.to_vec(), limits)?;
            let mut plan = plan;
            if !save.is_macro_type() && confirm_vba_drop && has_vba(&package) {
                plan = plan.op(Op::DropVba);
            }
            plan.op(Op::Retype {
                extension: save.extension().to_owned(),
            })
            .save(&mut package)
        }
    }
}

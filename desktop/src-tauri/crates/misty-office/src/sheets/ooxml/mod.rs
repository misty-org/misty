mod discovery;
mod error;
mod limits;
mod opc;

pub use discovery::{ContentTypes, SheetEntry, SpreadsheetPackage};
pub use error::OoxmlError;
pub use limits::{OoxmlLimits, SpreadsheetLimits};
pub use opc::{Relationship, SheetRef, parse_relationships, parse_sheet_refs, resolve_target};

#[cfg(test)]
mod tests;

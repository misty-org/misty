// SPDX-License-Identifier: Apache-2.0

mod builder;
mod code_page;
mod error;
mod import;
mod lexer;
mod limits;
mod report;
mod tables;

#[cfg(test)]
mod tests;

pub use code_page::{CodePage, code_page};
pub use error::RtfError;
pub use import::{RtfImport, import_rtf, probe_rtf};
pub use lexer::is_rtf;
pub use limits::RtfLimits;
pub use report::{
    RtfCompatibilityEntry, RtfCompatibilityReport, RtfModelOutcome, RtfRetentionOutcome,
};

pub const RTF_MIME: &str = "application/rtf";

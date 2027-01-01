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
            Self::MalformedArchive => formatter.write_str("ZIP package structure is malformed"),
            Self::Cancelled => formatter.write_str("ZIP package operation was cancelled"),
            Self::UnsafePartName => formatter.write_str("ZIP package part name is unsafe"),
            Self::DuplicatePart => formatter.write_str("ZIP package contains a duplicate part"),
            Self::EncryptedEntry => formatter.write_str("encrypted ZIP entries are unsupported"),
            Self::UnsupportedCompression => {
                formatter.write_str("ZIP entry compression method is unsupported")
            }
            Self::OverlappingEntries => formatter.write_str("ZIP entry data ranges overlap"),
            Self::SpecialEntry => formatter.write_str("ZIP package contains a special entry"),
            Self::PartNotFound => formatter.write_str("ZIP package part was not found"),
            Self::PartReadFailed => {
                formatter.write_str("ZIP package part could not be fully verified")
            }
        }
    }
}

impl Error for PackageError {}

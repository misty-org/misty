use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RtfError {
    NotRtf,
    LimitAboveCeiling {
        limit: &'static str,
        configured: u64,
        ceiling: u64,
    },
    LimitExceeded {
        limit: &'static str,
        observed: u64,
        allowed: u64,
    },
    Malformed {
        reason: &'static str,
    },
    Model {
        reason: String,
    },
}

impl fmt::Display for RtfError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRtf => formatter.write_str("input does not carry an RTF signature"),
            Self::LimitAboveCeiling {
                limit,
                configured,
                ceiling,
            } => write!(
                formatter,
                "limit {limit} value {configured} exceeds hard ceiling {ceiling}"
            ),
            Self::LimitExceeded {
                limit,
                observed,
                allowed,
            } => write!(
                formatter,
                "limit {limit} observed {observed} exceeds allowed {allowed}"
            ),
            Self::Malformed { reason } => write!(formatter, "malformed RTF: {reason}"),
            Self::Model { reason } => write!(formatter, "normalized model: {reason}"),
        }
    }
}

impl Error for RtfError {}

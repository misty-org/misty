//! Deterministic total v0-to-v1 migration.

use std::fmt;

use super::*;
use crate::{ModelError, SnapshotError};

/// A deterministic v0-to-v1 migration failure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MigrationError {
    /// The v0 source failed its own invariants.
    InvalidSource(ModelError),
    /// Migration produced an invalid v1 document (an internal defect, e.g. a
    /// source run whose grapheme count exceeds `u32::MAX`).
    ProducedInvalidV1(ModelError),
    /// The synthesized id space was exhausted.
    IdSpaceExhausted,
    /// The v0 source populated the extension map, which v1 cannot represent.
    UnsupportedSourceExtensions,
}

impl fmt::Display for MigrationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSource(error) => write!(formatter, "v0 source is invalid: {error}"),
            Self::ProducedInvalidV1(error) => {
                write!(
                    formatter,
                    "migration produced an invalid v1 document: {error}"
                )
            }
            Self::IdSpaceExhausted => formatter.write_str("synthesized node id space is exhausted"),
            Self::UnsupportedSourceExtensions => {
                formatter.write_str("v0 source extension map cannot migrate to v1")
            }
        }
    }
}

impl std::error::Error for MigrationError {}

impl From<MigrationError> for SnapshotError {
    fn from(error: MigrationError) -> Self {
        match error {
            MigrationError::InvalidSource(model) | MigrationError::ProducedInvalidV1(model) => {
                Self::InvalidModel(model)
            }
            MigrationError::IdSpaceExhausted => Self::LimitExceeded {
                limit: "synthesized_node_ids",
                observed: usize::MAX,
                allowed: usize::MAX,
            },
            MigrationError::UnsupportedSourceExtensions => {
                Self::InvalidModel(ModelError::UnsupportedV0Extensions)
            }
        }
    }
}

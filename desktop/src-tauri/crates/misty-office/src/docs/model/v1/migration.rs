use std::fmt;

use crate::docs::model::{ModelError, SnapshotError};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MigrationError {
    InvalidSource(ModelError),
    ProducedInvalidV1(ModelError),
    IdSpaceExhausted,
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

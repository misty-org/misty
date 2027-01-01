use core::fmt;

#[derive(Debug)]
#[non_exhaustive]
pub enum ModelError {
    Invariant(&'static str),
    Snapshot(serde_json::Error),
    SnapshotTooLarge {
        what: &'static str,
        limit: u64,
        asked: u64,
    },
}

impl ModelError {
    pub fn code(&self) -> &'static str {
        match self {
            ModelError::Invariant(_) => "SHEETS-MDL-0001",
            ModelError::Snapshot(_) => "SHEETS-MDL-0004",
            ModelError::SnapshotTooLarge { .. } => "SHEETS-MDL-0005",
        }
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] ", self.code())?;
        match self {
            ModelError::Invariant(msg) => write!(f, "model invariant violated: {msg}"),
            ModelError::Snapshot(err) => write!(f, "snapshot (de)serialization failed: {err}"),
            ModelError::SnapshotTooLarge { what, limit, asked } => write!(
                f,
                "this snapshot has {asked} {what}, over the {limit} one snapshot may have"
            ),
        }
    }
}

impl std::error::Error for ModelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ModelError::Snapshot(err) => Some(err),
            ModelError::Invariant(_) | ModelError::SnapshotTooLarge { .. } => None,
        }
    }
}

impl From<serde_json::Error> for ModelError {
    fn from(err: serde_json::Error) -> Self {
        ModelError::Snapshot(err)
    }
}

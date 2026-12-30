//! The storage backend (`InMemoryArtifactStore`) for `headless_office`.

use std::collections::HashMap;
use std::sync::Mutex;

use super::{ArtifactKey, ArtifactStore, OfficeWorkerError, StoredArtifact};

/// Thread-safe in-memory `ArtifactStore` useful for tests and ephemeral workspaces.
#[derive(Default)]
pub struct InMemoryArtifactStore {
    items: Mutex<HashMap<ArtifactKey, StoredArtifact>>,
}

impl InMemoryArtifactStore {
    pub fn insert(&self, artifact: StoredArtifact) {
        if let Ok(mut map) = self.items.lock() {
            map.insert(artifact.key.clone(), artifact);
        }
    }

    pub fn get(&self, key: &ArtifactKey) -> Option<StoredArtifact> {
        self.items.lock().ok().and_then(|m| m.get(key).cloned())
    }
}

impl ArtifactStore for InMemoryArtifactStore {
    fn load(&self, key: &ArtifactKey) -> Result<StoredArtifact, OfficeWorkerError> {
        self.items
            .lock()
            .map_err(|_| OfficeWorkerError::StorageFailure {
                message: "Artifact store lock poisoned.".to_owned(),
            })?
            .get(key)
            .cloned()
            .ok_or_else(|| OfficeWorkerError::NotFound {
                message: format!(
                    "Artifact `{}` not found in space `{}`.",
                    key.artifact_id, key.space_id
                ),
            })
    }

    fn save_if_version(
        &self,
        key: &ArtifactKey,
        expected_version: u64,
        new_bytes: Vec<u8>,
    ) -> Result<u64, OfficeWorkerError> {
        let mut map = self
            .items
            .lock()
            .map_err(|_| OfficeWorkerError::StorageFailure {
                message: "Artifact store lock poisoned.".to_owned(),
            })?;
        let entry = map
            .get_mut(key)
            .ok_or_else(|| OfficeWorkerError::NotFound {
                message: format!("Artifact `{}` not found.", key.artifact_id),
            })?;
        if entry.version != expected_version {
            return Err(OfficeWorkerError::VersionConflict {
                expected: expected_version,
                actual: entry.version,
                message: format!(
                    "Version conflict while saving `{}`: expected {expected_version}, actual {}.",
                    entry.filename, entry.version
                ),
            });
        }
        entry.version += 1;
        entry.bytes = new_bytes;
        Ok(entry.version)
    }

    fn create_converted_copy(
        &self,
        source_key: &ArtifactKey,
        new_filename: &str,
        bytes: Vec<u8>,
    ) -> Result<StoredArtifact, OfficeWorkerError> {
        let copy_key = ArtifactKey::new(
            source_key.space_id.clone(),
            format!(
                "{}-converted-{}",
                source_key.artifact_id,
                uuid::Uuid::new_v4().simple()
            ),
        );
        let created = StoredArtifact {
            key: copy_key.clone(),
            filename: new_filename.to_owned(),
            version: 1,
            bytes,
        };
        let mut map = self
            .items
            .lock()
            .map_err(|_| OfficeWorkerError::StorageFailure {
                message: "Artifact store lock poisoned.".to_owned(),
            })?;
        map.insert(copy_key, created.clone());
        Ok(created)
    }
}

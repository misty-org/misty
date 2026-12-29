//! Storage backends (`InMemoryArtifactStore` & `FilesystemArtifactStore`) for
//! `headless_office`. All disk I/O routes through `misty_core::files::fs`.

use std::collections::HashMap;
use std::path::PathBuf;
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

/// Filesystem-backed `ArtifactStore` routing all I/O through `misty_core::files::fs`
/// (preserving Misty's file access gate).
pub struct FilesystemArtifactStore {
    root: PathBuf,
    versions: Mutex<HashMap<ArtifactKey, (String, u64)>>,
}

impl FilesystemArtifactStore {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            versions: Mutex::new(HashMap::new()),
        }
    }

    pub fn register_existing(
        &self,
        key: ArtifactKey,
        filename: String,
        version: u64,
    ) -> Result<(), OfficeWorkerError> {
        self.versions
            .lock()
            .map_err(|_| OfficeWorkerError::StorageFailure {
                message: "Filesystem store lock poisoned.".to_owned(),
            })?
            .insert(key, (filename, version));
        Ok(())
    }

    fn path_for(&self, key: &ArtifactKey, filename: &str) -> PathBuf {
        self.root
            .join(&key.space_id)
            .join(&key.artifact_id)
            .join(filename)
    }
}

impl ArtifactStore for FilesystemArtifactStore {
    fn load(&self, key: &ArtifactKey) -> Result<StoredArtifact, OfficeWorkerError> {
        let (filename, version) = self
            .versions
            .lock()
            .map_err(|_| OfficeWorkerError::StorageFailure {
                message: "Filesystem store lock poisoned.".to_owned(),
            })?
            .get(key)
            .cloned()
            .ok_or_else(|| OfficeWorkerError::NotFound {
                message: format!("Artifact `{}` not registered.", key.artifact_id),
            })?;
        let path = self.path_for(key, &filename);
        let bytes = misty_core::files::fs::read(&path).map_err(|e| OfficeWorkerError::StorageFailure {
            message: format!("Could not read `{}`: {e}", path.display()),
        })?;
        Ok(StoredArtifact {
            key: key.clone(),
            filename,
            version,
            bytes,
        })
    }

    fn save_if_version(
        &self,
        key: &ArtifactKey,
        expected_version: u64,
        new_bytes: Vec<u8>,
    ) -> Result<u64, OfficeWorkerError> {
        let mut guard = self
            .versions
            .lock()
            .map_err(|_| OfficeWorkerError::StorageFailure {
                message: "Filesystem store lock poisoned.".to_owned(),
            })?;
        let (filename, version) =
            guard
                .get_mut(key)
                .ok_or_else(|| OfficeWorkerError::NotFound {
                    message: format!("Artifact `{}` not registered.", key.artifact_id),
                })?;
        if *version != expected_version {
            return Err(OfficeWorkerError::VersionConflict {
                expected: expected_version,
                actual: *version,
                message: format!(
                    "Version conflict for `{filename}`: expected {expected_version}, actual {}.",
                    *version
                ),
            });
        }
        let path = self
            .root
            .join(&key.space_id)
            .join(&key.artifact_id)
            .join(&*filename);
        misty_core::files::fs::write(&path, &new_bytes).map_err(|e| OfficeWorkerError::StorageFailure {
            message: format!("Could not write `{}`: {e}", path.display()),
        })?;
        *version += 1;
        Ok(*version)
    }

    fn create_converted_copy(
        &self,
        source_key: &ArtifactKey,
        new_filename: &str,
        bytes: Vec<u8>,
    ) -> Result<StoredArtifact, OfficeWorkerError> {
        let copy_id = format!(
            "{}-converted-{}",
            source_key.artifact_id,
            uuid::Uuid::new_v4().simple()
        );
        let copy_key = ArtifactKey::new(source_key.space_id.clone(), copy_id);
        let dir = self
            .root
            .join(&copy_key.space_id)
            .join(&copy_key.artifact_id);
        misty_core::files::fs::create_dir_all(&dir).map_err(|e| OfficeWorkerError::StorageFailure {
            message: format!("Could not create directory `{}`: {e}", dir.display()),
        })?;
        let path = dir.join(new_filename);
        misty_core::files::fs::write(&path, &bytes).map_err(|e| OfficeWorkerError::StorageFailure {
            message: format!("Could not write converted copy `{}`: {e}", path.display()),
        })?;
        self.versions
            .lock()
            .map_err(|_| OfficeWorkerError::StorageFailure {
                message: "Filesystem store lock poisoned.".to_owned(),
            })?
            .insert(copy_key.clone(), (new_filename.to_owned(), 1));
        Ok(StoredArtifact {
            key: copy_key,
            filename: new_filename.to_owned(),
            version: 1,
            bytes,
        })
    }
}

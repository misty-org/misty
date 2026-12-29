use crate::storage::tabs::{
    recovery::{validate_key, RecoveryRecord, RecoveryStore, MAX_BYTES},
    sealed::OldRecovery,
    Error, Result,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Slot {
    key: String,
    base: u64,
    value: String,
}

fn retryable(error: &Error) -> bool {
    matches!(error, Error::Storage(_) | Error::TooLarge)
}

impl RecoveryStore {
    pub fn read(&self, key: &str) -> Result<Option<RecoveryRecord>> {
        let saved = self.read_saved(key);
        let Some((base, value)) = self.pending_slot(key)? else {
            return saved;
        };
        let revision = match &saved {
            Ok(record) => record.as_ref().map_or(0, |r| r.revision),
            Err(_) => base,
        };
        if revision != base {
            return saved;
        }
        Ok(Some(RecoveryRecord {
            revision,
            value,
            pending: true,
        }))
    }

    pub fn write(&mut self, key: &str, expected: u64, value: &str) -> Result<RecoveryRecord> {
        validate_key(key)?;
        if value.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        let _ = self.replay_pending();
        match self.write_saved(key, expected, value) {
            Ok(record) => {
                self.remove_slot(key)?;
                Ok(record)
            }
            Err(error) if retryable(&error) => {
                self.save_slot(key, expected, value)?;
                Ok(RecoveryRecord {
                    revision: expected,
                    value: value.into(),
                    pending: true,
                })
            }
            Err(error) => Err(error),
        }
    }

    pub fn pending_keys(&self) -> Result<Vec<String>> {
        let mut keys = Vec::new();
        for path in slot_paths(&self.pending)? {
            if let Some(slot) = read_slot(&path)? {
                keys.push(slot.key);
            }
        }
        keys.sort();
        Ok(keys)
    }

    pub(crate) fn replay_pending(&mut self) -> Result<()> {
        for path in slot_paths(&self.pending)? {
            let Some(slot) = read_slot(&path)? else {
                continue;
            };
            validate_key(&slot.key)?;
            let value = slot.value;
            let saved = self.read_saved(&slot.key)?;
            let revision = saved.as_ref().map_or(0, |r| r.revision);
            let landed = saved.as_ref().is_some_and(|r| r.value == value);
            if landed || revision != slot.base {
                remove(&path)?;
                continue;
            }
            match self.write_saved(&slot.key, slot.base, &value) {
                Ok(_) => remove(&path)?,
                Err(error) if retryable(&error) => return Err(error),
                Err(_) => remove(&path)?,
            }
        }
        Ok(())
    }

    fn pending_slot(&self, key: &str) -> Result<Option<(u64, String)>> {
        let Some(slot) = read_slot(&slot_path(&self.pending, key))? else {
            return Ok(None);
        };
        if slot.key != key {
            return Err(Error::Identity);
        }
        Ok(Some((slot.base, slot.value)))
    }

    fn save_slot(&self, key: &str, base: u64, value: &str) -> Result<()> {
        save(&self.pending, key, base, value)
    }

    fn remove_slot(&self, key: &str) -> Result<()> {
        remove(&slot_path(&self.pending, key))
    }
}

fn save(pending: &Path, key: &str, base: u64, value: &str) -> Result<()> {
    let slot = serde_json::to_vec(&Slot {
        key: key.into(),
        base,
        value: value.into(),
    })?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(pending).map_err(|_| Error::Recovery)?;
    let path = slot_path(pending, key);
    let partial = path.with_extension("partial");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&partial).map_err(|_| Error::Recovery)?;
    file.write_all(&slot).map_err(|_| Error::Recovery)?;
    file.sync_all().map_err(|_| Error::Recovery)?;
    fs::rename(&partial, &path).map_err(|_| Error::Recovery)
}

fn slot_path(pending: &Path, key: &str) -> PathBuf {
    pending.join(format!(
        "{}.slot",
        hex::encode(Sha256::digest(key.as_bytes()))
    ))
}

fn slot_paths(pending: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(pending) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(Error::Recovery),
    };
    let mut paths = Vec::new();
    for entry in entries.take(1024) {
        let path = entry.map_err(|_| Error::Recovery)?.path();
        if path.extension().is_some_and(|ext| ext == "slot") {
            paths.push(path);
        }
    }
    Ok(paths)
}

pub(crate) fn unseal_slots(pending: &Path, old: &OldRecovery) -> Result<()> {
    #[derive(Deserialize)]
    struct Sealed {
        key: String,
        base: u64,
        envelope: serde_json::Value,
    }
    for path in slot_paths(pending)? {
        let bytes = fs::read(&path).map_err(|_| Error::Recovery)?;
        // A slot already converted by an interrupted run is plain.
        if let Ok(Sealed {
            key,
            base,
            envelope,
        }) = serde_json::from_slice(&bytes)
        {
            let record = format!("workspace-recovery:pending:v1:{key}:{base}");
            save(
                pending,
                &key,
                base,
                &old.open(&record, &envelope.to_string())?,
            )?;
        }
    }
    Ok(())
}

fn read_slot(path: &Path) -> Result<Option<Slot>> {
    match fs::metadata(path) {
        Ok(meta) if meta.len() > (MAX_BYTES * 2) as u64 => return Err(Error::TooLarge),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Error::Recovery),
    }
    let bytes = fs::read(path).map_err(|_| Error::Recovery)?;
    Ok(Some(serde_json::from_slice(&bytes)?))
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(Error::Recovery),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_behind_the_database_is_dropped_not_replayed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.sqlite");
        let mut store = RecoveryStore::open(&path, || Ok(None)).unwrap();
        store.write("workspace", 0, "first").unwrap();
        store.save_slot("workspace", 1, "older pending").unwrap();
        store.write_saved("workspace", 1, "newer").unwrap();
        assert_eq!(store.read("workspace").unwrap().unwrap().value, "newer");
        store.replay_pending().unwrap();
        assert!(store.pending_keys().unwrap().is_empty());
        let read = store.read("workspace").unwrap().unwrap();
        assert_eq!(
            (read.revision, read.value.as_str(), read.pending),
            (2, "newer", false)
        );
    }
}

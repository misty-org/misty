// Read-only CSV/TSV pages, accessed through the existing workspace file gate.
// Revisions identify one snapshot, never authorize a path. Every request,
// including a cache validation, must pass workspace_path before and after I/O.
use super::{MAX_BYTES, MAX_READ_BYTES};
use serde::Deserialize;
use std::{
    fs::Metadata,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const MAX_CHUNK: u64 = 256 * 1024;
pub(super) const UNAVAILABLE: &str = "Reload the table to check the current file.";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasetRange {
    pub offset: u64,
    pub length: u64,
    pub revision: String,
}

pub(super) fn revision(path: &Path, meta: &Metadata) -> Option<String> {
    let extension = path.extension()?.to_str()?;
    if !meta.is_file()
        || meta.len() <= MAX_READ_BYTES as u64
        || meta.len() > MAX_BYTES
        || !(extension.eq_ignore_ascii_case("csv") || extension.eq_ignore_ascii_case("tsv"))
    {
        return None;
    }
    let mut key = blake3::Hasher::new();
    key.update(path.as_os_str().as_encoded_bytes());
    key.update(&meta.len().to_le_bytes());
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    key.update(&modified.as_nanos().to_le_bytes());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        key.update(&meta.dev().to_le_bytes());
        key.update(&meta.ino().to_le_bytes());
        key.update(&meta.ctime().to_le_bytes());
        key.update(&meta.ctime_nsec().to_le_bytes());
    }
    Some(key.finalize().to_hex().to_string())
}

// The zero-length read is reserved for validating visible, cached pages.
pub(super) fn read(path: &Path, request: DatasetRange) -> Result<Vec<u8>, String> {
    let DatasetRange {
        offset,
        length,
        revision: expected,
    } = request;
    if length > MAX_CHUNK || (length == 0 && offset != 0) || expected.len() != 64 {
        return Err(UNAVAILABLE.into());
    }
    let verify = |meta: std::io::Result<Metadata>| -> Result<(), String> {
        let meta = meta.map_err(|_| UNAVAILABLE)?;
        if revision(path, &meta).as_deref() != Some(expected.as_str())
            || offset.checked_add(length).ok_or(UNAVAILABLE)? > meta.len()
        {
            return Err(UNAVAILABLE.into());
        }
        Ok(())
    };
    if misty_core::files::fs::canonicalize(path).ok().as_deref() != Some(path) {
        return Err(UNAVAILABLE.into());
    }
    verify(misty_core::files::fs::symlink_metadata(path))?;
    let mut bytes = vec![0; length as usize];
    if length > 0 {
        let mut file = misty_core::files::fs::File::open(path).map_err(|_| UNAVAILABLE)?;
        verify(file.metadata())?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|_| UNAVAILABLE)?;
        file.read_exact(&mut bytes).map_err(|_| UNAVAILABLE)?;
        verify(file.metadata())?;
        verify(misty_core::files::fs::symlink_metadata(path))?;
    }
    Ok(bytes)
}

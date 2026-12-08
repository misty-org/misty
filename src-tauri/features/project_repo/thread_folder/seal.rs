use zeroize::Zeroizing;

use crate::project_repo::seal::{open_with, seal_with, KeyRing, ProjectKey, SealError};

pub const CHUNK_MAGIC: &[u8; 4] = b"MSF1";
pub const MANIFEST_MAGIC: &[u8; 4] = b"MSN1";
const CHUNK_LABEL: &str = "misty thread folder";
const MANIFEST_LABEL: &str = "misty thread manifest";

fn context(channel_id: &str, thread_id: &str, version: Option<u64>) -> Vec<u8> {
    let mut context = Vec::new();
    let mut piece = |bytes: &[u8]| {
        context.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        context.extend_from_slice(bytes);
    };
    piece(channel_id.as_bytes());
    piece(thread_id.as_bytes());
    if let Some(version) = version {
        piece(version.to_string().as_bytes());
    }
    context
}

pub fn seal_chunk(key: &ProjectKey, project_id: &str, channel_id: &str, thread_id: &str, plain: &[u8]) -> Result<Vec<u8>, SealError> {
    seal_with(CHUNK_MAGIC, key, CHUNK_LABEL, project_id, &context(channel_id, thread_id, None), plain)
}

pub fn open_chunk(
    keys: &impl KeyRing,
    project_id: &str,
    channel_id: &str,
    thread_id: &str,
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, SealError> {
    open_with(CHUNK_MAGIC, keys, CHUNK_LABEL, project_id, &context(channel_id, thread_id, None), sealed)
}

pub fn seal_manifest(
    key: &ProjectKey,
    project_id: &str,
    channel_id: &str,
    thread_id: &str,
    version: u64,
    plain: &[u8],
) -> Result<Vec<u8>, SealError> {
    seal_with(MANIFEST_MAGIC, key, MANIFEST_LABEL, project_id, &context(channel_id, thread_id, Some(version)), plain)
}

pub fn open_manifest(
    keys: &impl KeyRing,
    project_id: &str,
    channel_id: &str,
    thread_id: &str,
    version: u64,
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, SealError> {
    open_with(MANIFEST_MAGIC, keys, MANIFEST_LABEL, project_id, &context(channel_id, thread_id, Some(version)), sealed)
}

pub fn epoch_of(sealed: &[u8]) -> Option<u64> {
    sealed.get(4..12).and_then(|bytes| bytes.try_into().ok()).map(u64::from_be_bytes)
}

pub fn hash_of(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

pub fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

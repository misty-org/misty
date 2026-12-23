use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn root(misty_dir: &Path) -> PathBuf {
    misty_dir.join("agent-workspaces")
}

pub(super) fn folder(misty_dir: &Path, key: &str) -> PathBuf {
    root(misty_dir).join(hex::encode(Sha256::digest(key.as_bytes())))
}

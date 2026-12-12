use ::files::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn root(misty_dir: &Path) -> PathBuf {
    misty_dir.join("agent-workspaces")
}

pub(super) fn folder(misty_dir: &Path, key: &str) -> PathBuf {
    root(misty_dir).join(hex::encode(Sha256::digest(key.as_bytes())))
}

pub fn forget(misty_dir: &Path, key: &str) -> Result<(), String> {
    let path = folder(misty_dir, key);
    match fs::remove_dir_all(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("shell_workspace_unavailable".into()),
    }
}

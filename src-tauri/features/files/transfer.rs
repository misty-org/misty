// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors) and Spacedrive (Apache-2.0,
// Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
use std::{
    io,
    path::{Path, PathBuf},
};

use file_access::disk::{fs_disk, place};
use serde::{Deserialize, Serialize};

use super::failed;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub path: String,
    pub error: String,
}

impl Failure {
    pub fn new(path: &Path, error: impl std::fmt::Display) -> Self {
        Self {
            path: path.display().to_string(),
            error: failed(path, error),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferResult {
    pub created: Vec<String>,
    pub failed: Vec<Failure>,
    pub cancelled: bool,
}

pub fn keep_both_name(dir: &Path, name: &str) -> PathBuf {
    let free = |candidate: &PathBuf| {
        matches!(
            fs_disk::symlink_metadata(candidate),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        )
    };
    place::keep_both_names(name)
        .map(|candidate| dir.join(candidate))
        .find(free)
        .unwrap_or_else(|| dir.join(format!("{name} {}", uuid::Uuid::new_v4())))
}

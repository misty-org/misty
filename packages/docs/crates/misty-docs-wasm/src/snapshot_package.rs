// SPDX-License-Identifier: Apache-2.0

//! Reading a shared snapshot: a document as normalized JSON with its media.

use std::collections::BTreeMap;

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SnapshotPackage {
    collab_snapshot_version: u32,
    pub(crate) document: String,
    pub(crate) resources: BTreeMap<String, Vec<u8>>,
}

const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;
const MAX_SNAPSHOT_RESOURCES: usize = 32 * 1024 * 1024;

fn check_resources(resources: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    if resources.len() > 2048
        || resources.keys().any(|id| id.is_empty() || id.len() > 1024)
        || resources.values().map(Vec::len).sum::<usize>() > MAX_SNAPSHOT_RESOURCES
    {
        return Err("The shared snapshot resource limit was exceeded.".to_owned());
    }
    Ok(())
}

pub(crate) fn read_snapshot_package(bytes: &[u8]) -> Result<Option<SnapshotPackage>, String> {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    if !bytes[start..].starts_with(b"{\"collabSnapshotVersion\":") {
        return Ok(None);
    }
    if bytes.len() > MAX_SNAPSHOT_BYTES {
        return Err("The shared snapshot exceeds 64 MiB.".to_owned());
    }
    let package: SnapshotPackage = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if package.collab_snapshot_version != 1 {
        return Err("Unsupported shared snapshot version.".to_owned());
    }
    check_resources(&package.resources)?;
    Ok(Some(package))
}

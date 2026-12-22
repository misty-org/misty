//! Unified host-enforced folder `GrantStore`.
//!
//! Consolidates `agent_file_grants` (per-agent Read/ReadWrite) and account
//! granted project roots behind one canonical containment check so Environment
//! preferences can NEVER implicitly escalate folder permissions.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use storage::store::Store;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GrantAccess {
    Read,
    ReadWrite,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HostFolderGrant {
    pub path: String,
    pub access: GrantAccess,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FolderVerification {
    pub granted: Vec<String>,
    pub pending: Vec<String>,
}

fn canonical_or_normalized(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn is_contained(target: &Path, root: &Path) -> bool {
    target == root || target.starts_with(root)
}

/// Lists all active host-enforced folder grants for an account + optional agent.
pub fn list_grants(store: &Store, account: &str, agent_id: Option<&str>) -> Vec<HostFolderGrant> {
    let mut out = Vec::new();
    let Ok(conn) = store.connect() else {
        return out;
    };

    // 1. Account-level granted project roots (from `space_folder_grant` / `store::add_project`)
    if let Ok(mut stmt) = conn.prepare(
        "SELECT local_path FROM local_agent_scopes WHERE device_id = ?1 OR device_id = ''",
    ) {
        if let Ok(rows) = stmt.query_map([account], |row| row.get::<_, String>(0)) {
            for path in rows.flatten() {
                if !path.trim().is_empty() {
                    out.push(HostFolderGrant {
                        path,
                        access: GrantAccess::ReadWrite,
                        source: "workspace_grant".into(),
                    });
                }
            }
        }
    }

    // 2. Per-agent explicit file grants (`agent_file_grants`, non-revoked only)
    if let Some(agent) = agent_id.filter(|a| !a.trim().is_empty()) {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT root, caps FROM agent_file_grants WHERE agent_id = ?1 AND revoked_at IS NULL",
        ) {
            if let Ok(rows) = stmt.query_map([agent], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            }) {
                for (path, caps) in rows.flatten() {
                    let access = if caps.eq_ignore_ascii_case("read_write")
                        || caps.eq_ignore_ascii_case("readwrite")
                        || caps.eq_ignore_ascii_case("write")
                    {
                        GrantAccess::ReadWrite
                    } else {
                        GrantAccess::Read
                    };
                    out.push(HostFolderGrant {
                        path,
                        access,
                        source: "agent_grant".into(),
                    });
                }
            }
        }
    }

    out
}

/// Checks whether `target` is covered by `grants` with at least `required` access.
pub fn check_access(
    grants: &[HostFolderGrant],
    target: &Path,
    required: GrantAccess,
) -> bool {
    let target_canon = canonical_or_normalized(target);
    grants.iter().any(|grant| {
        let root_canon = canonical_or_normalized(Path::new(&grant.path));
        let access_ok = match required {
            GrantAccess::Read => true,
            GrantAccess::ReadWrite => grant.access == GrantAccess::ReadWrite,
        };
        access_ok && is_contained(&target_canon, &root_canon)
    })
}

/// Splits Environment-requested folders into `granted` vs `pending` (non-escalation).
pub fn verify_requested_folders(
    grants: &[HostFolderGrant],
    requested: &[String],
    required: GrantAccess,
) -> FolderVerification {
    let mut granted = Vec::new();
    let mut pending = Vec::new();
    for raw in requested {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if check_access(grants, Path::new(trimmed), required) {
            granted.push(trimmed.to_owned());
        } else {
            pending.push(trimmed.to_owned());
        }
    }
    FolderVerification { granted, pending }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_non_escalation_and_read_write_granularity() {
        let grants = vec![
            HostFolderGrant {
                path: "/tmp/misty-grant-rw".into(),
                access: GrantAccess::ReadWrite,
                source: "workspace_grant".into(),
            },
            HostFolderGrant {
                path: "/tmp/misty-grant-ro".into(),
                access: GrantAccess::Read,
                source: "agent_grant".into(),
            },
        ];

        assert!(check_access(
            &grants,
            Path::new("/tmp/misty-grant-rw/sub"),
            GrantAccess::ReadWrite
        ));
        assert!(check_access(
            &grants,
            Path::new("/tmp/misty-grant-ro/file.rs"),
            GrantAccess::Read
        ));
        assert!(!check_access(
            &grants,
            Path::new("/tmp/misty-grant-ro/file.rs"),
            GrantAccess::ReadWrite
        ));
        assert!(!check_access(
            &grants,
            Path::new("/etc/passwd"),
            GrantAccess::Read
        ));

        let verified = verify_requested_folders(
            &grants,
            &[
                "/tmp/misty-grant-rw/src".into(),
                "/tmp/misty-grant-ro".into(),
                "/Users/ungranted".into(),
            ],
            GrantAccess::ReadWrite,
        );
        assert_eq!(verified.granted, vec!["/tmp/misty-grant-rw/src"]);
        assert_eq!(
            verified.pending,
            vec!["/tmp/misty-grant-ro", "/Users/ungranted"]
        );
    }
}

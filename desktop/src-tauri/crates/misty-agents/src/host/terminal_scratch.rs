// Private scratch home folders for scoped local workspace shells.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "Only prepares the host's own private scratch terminal storage"
)]

use misty_core::protocol::{HostError, ScratchOwner};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn private_directory(path: &Path) -> Result<(), HostError> {
    let unavailable =
        || HostError::Failed("Misty couldn't open the private terminal folder.".into());
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    if let Err(error) = builder.create(path) {
        if error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(unavailable());
        }
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|_| unavailable())?;
    if !metadata.is_dir() || std::fs::canonicalize(path).map_err(|_| unavailable())? != path {
        return Err(unavailable());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid takes no pointers and only reads our effective user id.
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o077 != 0 {
            return Err(unavailable());
        }
    }
    Ok(())
}

fn scratch_at(root: &Path, owner: &ScratchOwner) -> Result<PathBuf, HostError> {
    let key = serde_json::to_vec(&(&owner.account, &owner.profile, &owner.space))
        .map_err(|_| HostError::Denied("Invalid terminal scope.".into()))?;
    let digest = format!("{:x}", Sha256::digest(key));
    let base = root.join("terminal-scratch");
    let directory = base.join(&digest[..32]);
    private_directory(&base)?;
    private_directory(&directory)?;
    Ok(directory)
}

pub(super) fn folder(owner: &ScratchOwner) -> Result<PathBuf, HostError> {
    let root = misty_core::protocol::paths::misty_root()
        .filter(|path| path.is_absolute() && !path.is_symlink())
        .and_then(|path| path.canonicalize().ok())
        .ok_or_else(|| HostError::NotFound("Misty's storage is unavailable.".into()))?;
    scratch_at(&root, owner)
}

use std::path::{Path, PathBuf};

use misty_core::files::{agent_files::Want, Access};

use super::agent_authorize as authorize;

#[path = "agent_tools.rs"]
pub(crate) mod tools;

/// Where a wanted path really is, once the agent this thread works for may use it that way.
pub(crate) fn admit(want: &Want) -> Result<PathBuf, String> {
    authorize::authorize(&Want {
        path: checked(&want.path, want.access)?,
        ..want.clone()
    })
}

pub(crate) fn admit_path(path: &Path, access: Access) -> Result<PathBuf, String> {
    admit(&Want::one(path, access))
}

/// What holds for every agent, whatever the person let it reach.
pub(super) fn checked(path: &Path, access: Access) -> Result<PathBuf, String> {
    let path = &super::asked_path(path.to_string_lossy().trim())?;
    if !path.is_absolute() || !misty_core::files::is_local_path(path) {
        return Err("Agents name full paths on this device's own drives.".into());
    }
    if path
        .components()
        .any(|part| part.as_os_str() == ".misty-agent-trash")
    {
        return Err(
            "Misty's old agent trash is the person's to look over. Nothing was done.".into(),
        );
    }
    misty_core::files::disk::check_agent(path, access)
        .map_err(|error| super::failed(path, error))?;
    Ok(path.to_path_buf())
}

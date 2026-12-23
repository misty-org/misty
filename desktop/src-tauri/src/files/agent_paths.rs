use std::path::{Path, PathBuf};

use ::files::Access;

#[path = "agent_tools.rs"]
pub(crate) mod tools;

pub fn admit(path: &str, access: Access) -> Result<PathBuf, String> {
    let path = super::asked_path(path.trim())?;
    admit_path(&path, access)
}

/// `admit` for a change or a copy that takes a folder with everything in it.
pub(crate) fn admit_whole(path: &str, access: Access) -> Result<PathBuf, String> {
    let path = admit(path, access)?;
    if let Some(caller) = super::agent_authorize::caller() {
        super::agent_authorize::whole(&caller, &path, access)?;
    }
    Ok(path)
}

pub(crate) fn admit_path(path: &Path, access: Access) -> Result<PathBuf, String> {
    let path = checked(path, access)?;
    super::agent_authorize::authorize(&path, access)?;
    Ok(path)
}

/// What holds for every agent, whatever the person let it reach.
pub(super) fn checked(path: &Path, access: Access) -> Result<PathBuf, String> {
    let path = &super::asked_path(&path.to_string_lossy())?;
    if !path.is_absolute() || !::files::is_local_path(path) {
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
    ::files::disk::check_agent(path, access).map_err(|error| super::failed(path, error))?;
    Ok(path.to_path_buf())
}

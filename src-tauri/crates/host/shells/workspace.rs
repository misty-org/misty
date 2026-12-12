use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use sha2::{Digest, Sha256};

use super::SharedFolder;

pub const MAX_WORKSPACE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const SIZE_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(3);
pub const SHARED_FOLDER_LINK: &str = "shared-folder";
const PLACE: &str = "agent-workspaces";

pub fn folder_for(misty_dir: &Path, key: &str) -> PathBuf {
    let digest = Sha256::digest(key.as_bytes());
    let name: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    misty_dir.join(PLACE).join(name)
}

pub(super) fn check_place(workspace: &Path) -> Result<(), String> {
    let named = workspace
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit()));
    let placed = workspace
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == PLACE);
    if workspace.is_absolute() && named && placed {
        Ok(())
    } else {
        Err("shell_workspace_missing".into())
    }
}

pub fn prepare(path: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(path).map_err(|_| "shell_workspace_unavailable".to_owned())?;
    restrict_to_owner(path);
    let path = fs::canonicalize(path).map_err(|_| "shell_workspace_unavailable".to_owned())?;
    if folder_bytes(&path) > MAX_WORKSPACE_BYTES {
        return Err("shell_workspace_full".into());
    }
    fs::create_dir_all(path.join(".tmp")).map_err(|_| "shell_workspace_unavailable".to_owned())?;
    Ok(path)
}

pub async fn stop_when_full(
    workspace: PathBuf,
    max_bytes: u64,
    stop: Arc<AtomicBool>,
    full: Arc<AtomicBool>,
) {
    loop {
        tokio::time::sleep(SIZE_CHECK_INTERVAL).await;
        let measured = workspace.clone();
        let Ok(bytes) = tokio::task::spawn_blocking(move || folder_bytes(&measured)).await else {
            return;
        };
        if bytes > max_bytes {
            full.store(true, Ordering::Release);
            stop.store(true, Ordering::Release);
            return;
        }
    }
}

#[cfg(unix)]
fn restrict_to_owner(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn restrict_to_owner(_path: &Path) {}

pub(super) fn link_folder(
    workspace: &Path,
    folder: Option<&SharedFolder>,
) -> Result<Option<&'static str>, String> {
    let link = workspace.join(SHARED_FOLDER_LINK);
    if let Ok(metadata) = fs::symlink_metadata(&link) {
        let removed = if metadata.is_dir() && !metadata.file_type().is_symlink() {
            fs::remove_dir_all(&link)
        } else {
            remove_link(&link)
        };
        removed.map_err(|_| "shell_workspace_unavailable".to_owned())?;
    }
    let Some(folder) = folder else {
        return Ok(None);
    };
    make_link(&folder.root, &link).map_err(|_| "shell_folder_unavailable".to_owned())?;
    Ok(Some(SHARED_FOLDER_LINK))
}

#[cfg(unix)]
fn remove_link(link: &Path) -> std::io::Result<()> {
    fs::remove_file(link)
}

#[cfg(windows)]
fn remove_link(link: &Path) -> std::io::Result<()> {
    fs::remove_dir(link).or_else(|_| fs::remove_file(link))
}

#[cfg(unix)]
fn make_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn make_link(target: &Path, link: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::ErrorKind::Other.into())
    }
}

fn folder_bytes(folder: &Path) -> u64 {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => folder_bytes(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

#[cfg(target_os = "macos")]
pub(super) fn mark_from_agent(path: &Path) {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    const NAME: &std::ffi::CStr = c"com.apple.quarantine";
    let Ok(file) = CString::new(path.as_os_str().as_bytes()) else {
        return;
    };
    // SAFETY: both are NUL-terminated, and a null buffer only asks for the value's size.
    let existing =
        unsafe { libc::getxattr(file.as_ptr(), NAME.as_ptr(), std::ptr::null_mut(), 0, 0, 0) };
    if existing >= 0 {
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let id: String = Sha256::digest(format!("{}:{now}", path.display()).as_bytes())[..16]
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    let value = format!(
        "0081;{now:08x};Misty;{}-{}-{}-{}-{}",
        &id[..8],
        &id[8..12],
        &id[12..16],
        &id[16..20],
        &id[20..32]
    );
    // SAFETY: both names are NUL-terminated, and the value's pointer and length belong together.
    unsafe {
        libc::setxattr(
            file.as_ptr(),
            NAME.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_workspace_in_its_place_is_taken() {
        let good = folder_for(Path::new("/Users/me/.misty/dev/default"), "acct\nchat");
        assert!(check_place(&good).is_ok());
        assert!(check_place(Path::new("/Users/me")).is_err());
        assert!(check_place(Path::new("/tmp/agent-workspaces/../x")).is_err());
        assert!(check_place(Path::new("agent-workspaces/abc")).is_err());
    }
}

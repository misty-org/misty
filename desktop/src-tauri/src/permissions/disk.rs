//! The person's yes to Files opening this computer, and their yes to agents deleting files.
use std::path::{Path, PathBuf};

use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use super::{store, Asking};

pub(super) const DISK: &str = "grant:disk";
pub(super) const OPENED: &str = "files:opened-folders";
const AGENT_DELETE: &str = "permission:agent-delete";

const DISK_TITLE: &str = "Let Files open this computer?";
const DISK_MESSAGE: &str = "Files will show and change the files you can reach, as Finder does. Misty's own data, your keychains and system folders stay closed. Agents still have to ask.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskAccess {
    Off,
    /// The person said yes, but macOS hasn't given Misty Full Disk Access, so some folders fail.
    System,
    On,
}

impl DiskAccess {
    pub(super) fn of(allowed: bool, whole_disk: bool) -> Self {
        match (allowed, whole_disk) {
            (false, _) => Self::Off,
            (true, false) => Self::System,
            (true, true) => Self::On,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::System => "system",
            Self::On => "on",
        }
    }
}

pub fn disk_access(_app: &AppHandle) -> DiskAccess {
    let allowed = ::files::disk::files_allowed();
    let whole_disk = allowed && ::files::disk::system_allows_whole_disk();
    ::files::protected::set_whole_disk(whole_disk);
    DiskAccess::of(allowed, whole_disk)
}

fn open_gate() {
    ::files::protected::set_whole_disk(::files::disk::system_allows_whole_disk());
    ::files::disk::allow_files();
}

/// Asks in the system's own dialog, so a page can't answer for the person, and opens the gate at
/// once on a yes.
pub fn allow_disk(app: &AppHandle) -> bool {
    if ::files::disk::files_allowed() {
        return true;
    }
    let Some(_asking) = Asking::start(DISK) else {
        return false;
    };
    let (send, receive) = std::sync::mpsc::channel();
    app.dialog()
        .message(DISK_MESSAGE)
        .title(DISK_TITLE)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Allow access".into(),
            "Cancel".into(),
        ))
        .show(move |allowed| {
            let _ = send.send(allowed);
        });
    if !receive.recv().unwrap_or(false) {
        return false;
    }
    store::write(app, DISK, true);
    open_gate();
    true
}

/// Closes the gate first, whatever happens to the saved answer.
pub fn revoke_disk(app: &AppHandle) -> Result<(), String> {
    ::files::disk::revoke_files();
    if store::write(app, DISK, false) {
        Ok(())
    } else {
        Err(
            "Files is closed now, but Misty couldn't save that. Turn it off again before you quit."
                .into(),
        )
    }
}

pub(super) fn restore_disk(app: &AppHandle) {
    if let Some(connection) = store::connect(app) {
        let opened = store::read_paths(&connection, OPENED).unwrap_or_default();
        ::files::protected::load_opened(opened);
    }
    if store::read(app, DISK) {
        open_gate();
    }
}

/// Notes that the person opened a folder macOS asks about, so search may read it from now on.
/// Returns that folder the first time.
pub fn remember_opened(app: &AppHandle, path: &Path) -> Option<PathBuf> {
    let root = ::files::protected::note_opened(path)?;
    let saved = store::connect(app)
        .is_some_and(|mut connection| store::add_path(&mut connection, OPENED, &root).is_ok());
    if !saved {
        eprintln!("Could not save that {} was opened.", root.display());
    }
    Some(root)
}

pub fn open_full_disk_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let opened = std::process::Command::new("/usr/bin/open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
            .stdin(std::process::Stdio::null())
            .status()
            .map_err(|error| error.to_string())?;
        if opened.success() {
            Ok(())
        } else {
            Err("System Settings couldn't be opened.".into())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Only macOS has this setting.".into())
    }
}

pub fn agent_delete_on(app: &AppHandle) -> bool {
    store::read(app, AGENT_DELETE)
}

pub fn allow_agent_delete(app: &AppHandle) -> bool {
    let Some(_asking) = Asking::start(AGENT_DELETE) else {
        return false;
    };
    let (send, receive) = std::sync::mpsc::channel();
    app.dialog()
        .message(
            "Letting agents delete files puts your device at serious risk. A deleted file can't be recovered, and Misty isn't responsible for anything that's lost. Agents will still ask before every delete.",
        )
        .title("Let agents delete files?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Let agents delete".into(),
            "Cancel".into(),
        ))
        .show(move |allowed| {
            let _ = send.send(allowed);
        });
    let allowed = receive.recv().unwrap_or(false);
    if allowed {
        store::write(app, AGENT_DELETE, true);
    }
    allowed
}

pub async fn allow_agent_delete_async(app: &AppHandle) -> bool {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || allow_agent_delete(&app))
        .await
        .unwrap_or(false)
}

pub fn stop_agent_delete(app: &AppHandle) {
    store::write(app, AGENT_DELETE, false);
}

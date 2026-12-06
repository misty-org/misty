use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

#[cfg(not(target_os = "macos"))]
use super::ask;
use super::{store, Asking, Prompt};

const DISK: &str = "grant:disk";
const AGENT_DELETE: &str = "permission:agent-delete";

#[cfg_attr(target_os = "macos", allow(dead_code))]
const DISK_PROMPT: Prompt = Prompt {
    title: "Let Files open the files on this computer?",
    message: "Files will show and change the files your user can reach, as Finder does. It never opens Misty's own data, your keychains or the system's folders. Agents you run can reach these files too, and they ask before changing anything.",
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DiskAccess {
    Off,
    System,
    On,
}

impl DiskAccess {
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::System => "system",
            Self::On => "on",
        }
    }
}

#[cfg(target_os = "macos")]
fn system_allows() -> bool {
    dirs::home_dir().is_some_and(|home| {
        file_access::fs::read_dir(home.join("Library/Application Support/com.apple.TCC")).is_ok()
    })
}

#[cfg(not(target_os = "macos"))]
fn system_allows() -> bool {
    true
}

#[cfg(target_os = "macos")]
fn open_system_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
        .spawn();
}

pub fn disk_access(app: &AppHandle) -> DiskAccess {
    if !store::read(app, DISK) {
        DiskAccess::Off
    } else if system_allows() {
        DiskAccess::On
    } else {
        DiskAccess::System
    }
}

pub fn disk_granted(app: &AppHandle) -> bool {
    disk_access(app) == DiskAccess::On
}

pub fn ensure_disk_grant(app: &AppHandle) -> bool {
    if disk_granted(app) {
        file_access::disk::allow_disk();
        return true;
    }
    if !store::read(app, DISK) {
        let Some(_asking) = Asking::start(DISK) else {
            return false;
        };
        #[cfg(not(target_os = "macos"))]
        if !ask(app, &DISK_PROMPT) {
            return false;
        }
        store::write(app, DISK, true);
    }
    if !system_allows() {
        #[cfg(target_os = "macos")]
        open_system_settings();
        return false;
    }
    file_access::disk::allow_disk();
    true
}

pub async fn ensure_disk_grant_async(app: &AppHandle) -> bool {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || ensure_disk_grant(&app))
        .await
        .unwrap_or(false)
}

pub fn restore_disk_grant(app: &AppHandle) {
    if disk_granted(app) {
        file_access::disk::allow_disk();
    }
}

pub fn revoke_disk_grant(app: &AppHandle) {
    store::write(app, DISK, false);
    file_access::disk::revoke_disk();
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
            "Letting agents delete files puts your computer at serious risk. A deleted file can't be recovered, and Misty isn't responsible for anything that's lost. Agents will still ask before every delete.",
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

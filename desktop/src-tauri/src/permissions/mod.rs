mod disk;
mod downloads;
mod store;

use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
};

pub use disk::{
    agent_delete_on, allow_agent_delete_async, allow_disk, disk_access, open_full_disk_settings,
    remember_opened, revoke_disk, stop_agent_delete,
};
use downloads::restore_downloads_grant;
pub use downloads::{downloads_granted, revoke_downloads_folder};
use tauri::AppHandle;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Permission {
    DesktopControl,
}

impl Permission {
    pub const ALL: [Permission; 1] = [Permission::DesktopControl];

    pub const fn id(self) -> &'static str {
        match self {
            Permission::DesktopControl => "permission-desktop-control",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|permission| permission.id() == id)
    }

    pub(crate) const fn scope(self) -> &'static str {
        match self {
            Permission::DesktopControl => "permission:desktop-control",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Permission::DesktopControl => "Control other apps",
        }
    }
}

#[cfg(test)]
const PROCESS_PERMISSIONS: [&str; 3] = [
    "permission-agent-shell",
    "permission-document-worker",
    "permission-page-reader",
];

pub fn is_on(app: &AppHandle, permission: Permission) -> bool {
    store::read(app, permission.scope())
}

pub fn restore(app: &AppHandle) {
    restore_downloads_grant(app);
    disk::restore_disk(app);
}

pub(crate) struct Asking(&'static str);

impl Asking {
    pub(crate) fn start(scope: &'static str) -> Option<Self> {
        let mut asking = ASKING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if asking.insert(scope) {
            Some(Self(scope))
        } else {
            None
        }
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        ASKING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(self.0);
    }
}

static ASKING: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Mutex::default);

#[cfg(test)]
mod tests;

pub struct Backing(pub storage::store::Store);

pub fn set(app: &AppHandle, permission: Permission, on: bool) {
    store::write(app, permission.scope(), on);
}

#[cfg(test)]
#[ctor::ctor]
fn isolate_tests() {
    ::files::paths::isolate_for_tests();
}

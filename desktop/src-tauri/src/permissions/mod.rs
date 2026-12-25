mod downloads;
mod store;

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
}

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

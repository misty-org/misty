//! macOS's own word that a drive came, went or was renamed, passed on to the Files page so its
//! sidebar reads the drives again at once.
use std::ptr::NonNull;

use block2::RcBlock;
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceDidMountNotification, NSWorkspaceDidRenameVolumeNotification,
    NSWorkspaceDidUnmountNotification,
};
use objc2_foundation::NSNotification;
use tauri::{AppHandle, Emitter};

pub const EVENT: &str = "files://drives";

pub(crate) fn install(app: &AppHandle) {
    let app = app.clone();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| {
        let _ = app.emit(EVENT, ());
    });
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the names are AppKit's own constants.
    let names = unsafe {
        [
            NSWorkspaceDidMountNotification,
            NSWorkspaceDidUnmountNotification,
            NSWorkspaceDidRenameVolumeNotification,
        ]
    };
    for name in names {
        // SAFETY: the block only emits an event, which any thread may do. The observer lives as
        // long as the app, so its token is kept for good.
        std::mem::forget(unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
        });
    }
}

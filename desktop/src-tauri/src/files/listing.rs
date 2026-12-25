// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! What a refusal from the disk says to the person.
use std::io;

const CLOSED_BY_SYSTEM: &str = "macOS keeps this folder closed to Misty.";

pub(crate) fn io_text(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => "It isn't there anymore.".to_owned(),
        io::ErrorKind::PermissionDenied
            if cfg!(target_os = "macos") && error.raw_os_error() == Some(libc::EPERM) =>
        {
            CLOSED_BY_SYSTEM.to_owned()
        }
        io::ErrorKind::PermissionDenied if error.raw_os_error().is_some() => {
            "Misty can't open this folder.".to_owned()
        }
        io::ErrorKind::AlreadyExists => "An item with that name is already there.".to_owned(),
        _ => error.to_string(),
    }
}

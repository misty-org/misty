// Adapted from Spacedrive's crates/fs-watcher/src/event.rs
// (https://github.com/spacedriveapp/spacedrive), Copyright 2026 Spacedrive Technology Inc.,
// licensed under the Apache License, Version 2.0 (https://www.apache.org/licenses/LICENSE-2.0).
// Changed for Misty. See NOTICE.
use notify::{
    event::{ModifyKind, RenameMode},
    EventKind,
};

use super::handler::{Change, Half, Raw};
use super::Root;

pub(super) fn raws(event: notify::Event, roots: &[Root]) -> Vec<Raw> {
    if event.need_rescan() {
        let paths: Vec<_> = if event.paths.is_empty() {
            roots.iter().map(|root| root.path.clone()).collect()
        } else {
            event.paths
        };
        return paths
            .into_iter()
            .map(|path| Raw::new(path, Change::Overflow, 0))
            .collect();
    }
    let cookie = event.tracker();
    let change = match event.kind {
        EventKind::Access(_) | EventKind::Other => return Vec::new(),
        EventKind::Create(_) => Change::Created,
        EventKind::Remove(_) => Change::Removed,
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => Change::Renamed(Half::From),
        EventKind::Modify(ModifyKind::Name(RenameMode::To)) => Change::Renamed(Half::To),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
            let mut paths = event.paths.into_iter();
            return match (paths.next(), paths.next()) {
                (Some(from), Some(to)) => vec![Raw {
                    to: Some(to),
                    cookie,
                    ..Raw::new(from, Change::Renamed(Half::Unknown), 0)
                }],
                _ => Vec::new(),
            };
        }
        EventKind::Modify(ModifyKind::Name(_)) => Change::Renamed(Half::Unknown),
        EventKind::Modify(_) | EventKind::Any => Change::Modified,
    };
    event
        .paths
        .into_iter()
        .map(|path| Raw {
            cookie,
            ..Raw::new(path, change, 0)
        })
        .collect()
}

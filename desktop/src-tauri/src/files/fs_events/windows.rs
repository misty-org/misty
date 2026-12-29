// Adapted from Spacedrive's crates/fs-watcher/src/platform/windows.rs
// (https://github.com/spacedriveapp/spacedrive), Copyright 2026 Spacedrive Technology Inc.,
// licensed under the Apache License, Version 2.0 (https://www.apache.org/licenses/LICENSE-2.0).
// Changed for Misty. See NOTICE.
use std::{
    ffi::OsString,
    time::{Duration, Instant},
};

use super::handler::{earliest, lowest, Change, Half, Handler, Pairs, Raw, Settle};
use super::{Event, Kind};

pub(super) const WINDOW: Duration = Duration::from_millis(100);

pub(super) struct Windows {
    renames: Pairs<()>,
    moves: Pairs<OsString>,
    settle: Settle,
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            renames: Pairs::new(WINDOW),
            moves: Pairs::new(WINDOW),
            settle: Settle::new(WINDOW),
        }
    }
}

impl Handler for Windows {
    fn take(&mut self, raw: Raw, now: Instant, out: &mut Vec<Event>) {
        let Raw {
            path,
            to,
            change,
            id,
            ..
        } = raw;
        if let (Change::Renamed(_), Some(to)) = (change, to) {
            self.settle.forget(&path);
            out.push(Event::renamed(path, to, id));
            return;
        }
        match change {
            Change::Overflow => {
                self.renames.forget_below(&path);
                self.moves.forget_below(&path);
                self.settle.forget_below(&path);
                out.push(Event::rescan(path, id));
            }
            Change::Renamed(Half::From) => {
                self.settle.forget(&path);
                self.renames.leave((), path, id, now, out);
            }
            Change::Renamed(Half::To) => self.renames.arrive((), path, id, now, out),
            Change::Renamed(Half::Unknown) | Change::Modified => self.settle.hold(path, id, now),
            Change::Removed => {
                self.settle.forget(&path);
                match path.file_name().map(|name| name.to_owned()) {
                    Some(name) => self.moves.leave(name, path, id, now, out),
                    None => out.push(Event::new(path, Kind::Removed, id)),
                }
            }
            Change::Created => match path.file_name().map(|name| name.to_owned()) {
                Some(name) if self.moves.leaving(&name) => {
                    self.moves.arrive(name, path, id, now, out)
                }
                _ => out.push(Event::new(path, Kind::Created, id)),
            },
        }
    }

    fn tick(&mut self, now: Instant, out: &mut Vec<Event>) {
        self.renames.tick(now, out);
        self.moves.tick(now, out);
        self.settle.tick(now, out);
    }

    fn due(&self) -> Option<Instant> {
        earliest(
            earliest(self.renames.due(), self.moves.due()),
            self.settle.due(),
        )
    }

    fn oldest(&self) -> Option<u64> {
        lowest(
            lowest(self.renames.oldest(), self.moves.oldest()),
            self.settle.oldest(),
        )
    }

    fn held(&self) -> usize {
        self.renames.len() + self.moves.len() + self.settle.len()
    }

    fn clear(&mut self) {
        self.renames.clear();
        self.moves.clear();
        self.settle.clear();
    }
}

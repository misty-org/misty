// Adapted from Spacedrive's crates/fs-watcher/src/platform/macos.rs
// (https://github.com/spacedriveapp/spacedrive), Copyright 2026 Spacedrive Technology Inc.,
// licensed under the Apache License, Version 2.0 (https://www.apache.org/licenses/LICENSE-2.0).
// Changed for Misty. See NOTICE.
use std::time::{Duration, Instant};

use super::handler::{earliest, lowest, Change, Handler, Pairs, Probe, Raw, Settle};
use super::{Event, Kind};

pub(super) const RENAME_WINDOW: Duration = Duration::from_millis(500);
pub(super) const SETTLE: Duration = Duration::from_millis(500);

pub(super) struct Mac<P> {
    probe: P,
    pairs: Pairs<u64>,
    settle: Settle,
}

impl<P: Probe> Mac<P> {
    pub(super) fn new(probe: P) -> Self {
        Self {
            probe,
            pairs: Pairs::new(RENAME_WINDOW),
            settle: Settle::new(SETTLE),
        }
    }
}

impl<P: Probe> Handler for Mac<P> {
    fn take(&mut self, raw: Raw, now: Instant, out: &mut Vec<Event>) {
        let Raw {
            path,
            change,
            inode,
            id,
            ..
        } = raw;
        match change {
            Change::Overflow => {
                self.pairs.forget_below(&path);
                self.settle.forget_below(&path);
                out.push(Event::rescan(path, id));
            }
            Change::Renamed(_) => {
                let present = self.probe.present(&path);
                let inode = inode.or_else(|| present.then(|| self.probe.inode(&path)).flatten());
                match (inode, present) {
                    (Some(inode), true) => self.pairs.arrive(inode, path, id, now, out),
                    (Some(inode), false) => {
                        self.settle.forget(&path);
                        self.pairs.leave(inode, path, id, now, out);
                    }
                    (None, true) => out.push(Event::new(path, Kind::Created, id)),
                    (None, false) => {
                        self.settle.forget(&path);
                        out.push(Event::new(path, Kind::Removed, id));
                    }
                }
            }
            Change::Created | Change::Removed => {
                if self.probe.present(&path) {
                    out.push(Event::new(path, Kind::Created, id));
                } else {
                    self.settle.forget(&path);
                    out.push(Event::new(path, Kind::Removed, id));
                }
            }
            Change::Modified => self.settle.hold(path, id, now),
        }
    }

    fn tick(&mut self, now: Instant, out: &mut Vec<Event>) {
        self.pairs.tick(now, out);
        self.settle.tick(now, out);
    }

    fn due(&self) -> Option<Instant> {
        earliest(self.pairs.due(), self.settle.due())
    }

    fn oldest(&self) -> Option<u64> {
        lowest(self.pairs.oldest(), self.settle.oldest())
    }

    fn held(&self) -> usize {
        self.pairs.len() + self.settle.len()
    }

    fn clear(&mut self) {
        self.pairs.clear();
        self.settle.clear();
    }
}

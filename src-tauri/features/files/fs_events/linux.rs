// Adapted from Spacedrive's crates/fs-watcher/src/platform/linux.rs
// (https://github.com/spacedriveapp/spacedrive), Copyright 2026 Spacedrive Technology Inc.,
// licensed under the Apache License, Version 2.0 (https://www.apache.org/licenses/LICENSE-2.0).
// Changed for Misty. See NOTICE.
use std::time::{Duration, Instant};

use super::handler::{earliest, lowest, Change, Half, Handler, Pairs, Probe, Raw, Settle};
use super::{Event, Kind};

pub(super) const RENAME_WINDOW: Duration = Duration::from_millis(200);
pub(super) const SETTLE: Duration = Duration::from_millis(100);

pub(super) struct Linux<P> {
    probe: P,
    pairs: Pairs<usize>,
    settle: Settle,
}

impl<P: Probe> Linux<P> {
    pub(super) fn new(probe: P) -> Self {
        Self {
            probe,
            pairs: Pairs::new(RENAME_WINDOW),
            settle: Settle::new(SETTLE),
        }
    }
}

impl<P: Probe> Handler for Linux<P> {
    fn take(&mut self, raw: Raw, now: Instant, out: &mut Vec<Event>) {
        let Raw {
            path,
            to,
            change,
            cookie,
            id,
            ..
        } = raw;
        match (change, cookie) {
            (Change::Overflow, _) => {
                self.pairs.forget_below(&path);
                self.settle.forget_below(&path);
                out.push(Event::rescan(path, id));
            }
            (Change::Renamed(_), Some(_)) if to.is_some() => {}
            (Change::Renamed(_), None) if to.is_some() => {
                if let Some(to) = to {
                    self.settle.forget(&path);
                    out.push(Event::renamed(path, to, id));
                }
            }
            (Change::Renamed(Half::From), Some(cookie)) => {
                self.settle.forget(&path);
                self.pairs.leave(cookie, path, id, now, out);
            }
            (Change::Renamed(Half::To), Some(cookie)) => {
                self.pairs.arrive(cookie, path, id, now, out);
            }
            (Change::Renamed(Half::From), None) => {
                self.settle.forget(&path);
                out.push(Event::new(path, Kind::Removed, id));
            }
            (Change::Renamed(Half::To), None) => out.push(Event::new(path, Kind::Created, id)),
            (Change::Renamed(Half::Unknown), _) => {
                if self.probe.present(&path) {
                    out.push(Event::new(path, Kind::Created, id));
                } else {
                    self.settle.forget(&path);
                    out.push(Event::new(path, Kind::Removed, id));
                }
            }
            (Change::Created, _) => {
                self.pairs.forget_leaving(&path);
                out.push(Event::new(path, Kind::Created, id));
            }
            (Change::Removed, _) => {
                self.settle.forget(&path);
                out.push(Event::new(path, Kind::Removed, id));
            }
            (Change::Modified, _) => {
                self.pairs.forget_leaving(&path);
                self.settle.hold(path, id, now);
            }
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

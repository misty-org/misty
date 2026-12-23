//! Undo and Redo for each Files window: the last fifty changes made there. Undoing never replaces
//! anything and never touches what changed since: each entry remembers what its items were when
//! Misty left them (`Stamp`), and an item that was edited, or whose name now belongs to something
//! else, is left alone and said so. A copy or a new item goes to the Trash, never away for good.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};

use ::files::{
    disk::{
        place,
        settle::{stamp, Stamp},
        walk::WalkFor,
    },
    Access,
};
use serde::Serialize;

use super::arrange::Kept;
use super::listing::io_text;
use super::remote::there::undo::{self as elsewhere, Elsewhere};
use super::transfer::cross_device;
use super::{failed, files_gate};

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Created(PathBuf),
    Renamed {
        from: PathBuf,
        to: PathBuf,
    },
    Moved(Vec<(PathBuf, PathBuf)>),
    Copied(Vec<PathBuf>),
    /// By trash ledger id; the ledger knows whether the item there is still the same one.
    Trashed(Vec<String>),
    Attributes {
        path: PathBuf,
        before: Kept,
        after: Kept,
    },
    /// Two parts of one change. The second is undone once nothing of the first is in the way: what a
    /// copy replaced comes back when the copy is gone.
    Both(Box<Change>, Box<Change>),
    /// A change that touched another of the person's computers.
    Elsewhere(Elsewhere),
}

impl Change {
    /// Each item the change left somewhere: its path in the change, where it is now, and whether
    /// what is inside it counts.
    fn items(&self, note: &mut dyn FnMut(&Path, &Path, bool)) {
        match self {
            Change::Created(path) => note(path, path, true),
            Change::Copied(paths) => paths.iter().for_each(|path| note(path, path, true)),
            // A folder may gain files where it is now: moving it back takes them along.
            Change::Renamed { to, .. } => note(to, to, false),
            Change::Moved(pairs) => {
                for (at, (_, to)) in pairs.iter().enumerate() {
                    note(to, &taken_along(to, &pairs[at + 1..]), false);
                }
            }
            Change::Both(first, second) => {
                first.items(note);
                second.items(note);
            }
            Change::Elsewhere(change) => change.here().for_each(|path| note(path, path, true)),
            Change::Trashed(_) | Change::Attributes { .. } => {}
        }
    }
}

/// Where an item is after the moves that came later: one of its folder took it along.
pub(super) fn taken_along(path: &Path, later: &[(PathBuf, PathBuf)]) -> PathBuf {
    if later.is_empty() || ::files::fs::symlink_metadata(path).is_ok() {
        return path.to_path_buf();
    }
    later.iter().fold(path.to_path_buf(), |path, (from, to)| {
        match path.strip_prefix(from) {
            Ok(rest) if !rest.as_os_str().is_empty() => to.join(rest),
            _ => path,
        }
    })
}

const MOST: usize = 50;
const CHANGED: &str = "It changed since, so it was left as it is.";

#[derive(Clone, Debug)]
struct Entry {
    label: &'static str,
    change: Change,
    left: HashMap<PathBuf, Stamp>,
    /// Something was in the way the last time, and nothing of it was undone.
    stuck: bool,
}

impl Entry {
    fn new(label: &'static str, change: Change) -> Self {
        let mut left = HashMap::new();
        let mut note = |path: &Path, now: &Path, inside| {
            if let Ok(stamp) = stamp(now, WalkFor::Files, inside) {
                left.insert(path.to_path_buf(), stamp);
            }
        };
        change.items(&mut note);
        Self {
            label,
            change,
            left,
            stuck: false,
        }
    }

    fn unchanged(&self, path: &Path, inside: bool) -> Result<(), Stopped> {
        let Some(was) = self.left.get(path) else {
            return Err(Stopped::Stale(failed(path, CHANGED)));
        };
        match stamp(path, WalkFor::Files, inside) {
            Ok(now) if now == *was => Ok(()),
            Ok(_) => Err(Stopped::Stale(failed(path, CHANGED))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(Stopped::Stale(failed(path, io_text(&error))))
            }
            Err(error) => Err(Stopped::Blocked(failed(path, io_text(&error)))),
        }
    }
}

/// Why an item wasn't undone.
enum Stopped {
    /// It can't be undone any more, so it leaves the list and earlier changes can be reached.
    Stale(String),
    /// Something is in the way, so it stays to be tried again. The second time in a row it goes behind
    /// the other changes, so that those can be reached.
    Blocked(String),
}

#[derive(Default)]
struct Stacks {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
}

impl Stacks {
    fn record(&mut self, entry: Entry) {
        self.undo.push(entry);
        if self.undo.len() > MOST {
            let extra = self.undo.len() - MOST;
            self.undo.drain(..extra);
        }
        self.redo.clear();
    }

    fn state(&self) -> UndoState {
        UndoState {
            undo: self
                .undo
                .last()
                .map(|entry| format!("Undo {}", entry.label)),
            redo: self
                .redo
                .last()
                .map(|entry| format!("Redo {}", entry.label)),
        }
    }
}

static WINDOWS: LazyLock<Mutex<HashMap<String, Stacks>>> = LazyLock::new(Mutex::default);

fn windows() -> std::sync::MutexGuard<'static, HashMap<String, Stacks>> {
    WINDOWS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn record(window: &str, label: &'static str, change: Change) {
    let entry = Entry::new(label, change);
    windows()
        .entry(window.to_owned())
        .or_default()
        .record(entry);
}

pub(crate) fn state_of(window: &str) -> UndoState {
    windows().get(window).map(Stacks::state).unwrap_or_default()
}

#[derive(Debug, Default, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct UndoState {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub undo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub redo: Option<String>,
}

#[derive(Default)]
struct Reverted {
    opposite: Option<Change>,
    left: Option<Change>,
    error: Option<String>,
}

impl Reverted {
    fn done(opposite: Change) -> Self {
        Self {
            opposite: Some(opposite),
            ..Self::default()
        }
    }

    fn stopped(change: Change, why: Stopped) -> Self {
        match why {
            Stopped::Stale(error) => Self {
                error: Some(error),
                ..Self::default()
            },
            Stopped::Blocked(error) => Self {
                left: Some(change),
                error: Some(error),
                ..Self::default()
            },
        }
    }
}

/// Moves an item back to where it was, and never onto something that is there now.
pub(crate) fn move_back(from: &Path, to: &Path) -> std::io::Result<()> {
    let (from_dir, from_name) = files_gate::parent(from, Access::Write)?;
    let (to_dir, to_name) = files_gate::parent(to, Access::Write)?;
    match place::rename_new(&from_dir, &from_name, &to_dir, &to_name) {
        Err(error) if cross_device(&error) => {
            super::transfer::move_across(from, to_dir.path(), &to_name)
        }
        other => other,
    }
}

fn revert_one_move(entry: &Entry, from: &Path, to: &Path) -> Result<(), Stopped> {
    entry.unchanged(to, false)?;
    move_back(to, from).map_err(|error| Stopped::Blocked(failed(to, io_text(&error))))?;
    super::search::note_renamed(to, from);
    Ok(())
}

fn revert_moves(entry: &Entry, pairs: Vec<(PathBuf, PathBuf)>) -> Reverted {
    let (mut back, mut left, mut first_error) = (Vec::new(), Vec::new(), None);
    // Last first, since an item may have moved to a place an earlier one had just left.
    for (from, to) in pairs.into_iter().rev() {
        match revert_one_move(entry, &from, &to) {
            Ok(()) => back.push((to, from)),
            Err(Stopped::Stale(error)) => {
                first_error.get_or_insert(error);
            }
            Err(Stopped::Blocked(error)) => {
                first_error.get_or_insert(error);
                left.push((from, to));
            }
        }
    }
    left.reverse();
    Reverted {
        opposite: (!back.is_empty()).then_some(Change::Moved(back)),
        left: (!left.is_empty()).then_some(Change::Moved(left)),
        error: first_error,
    }
}

fn revert(entry: &Entry) -> Reverted {
    match entry.change.clone() {
        Change::Created(path) => trash_again(entry, vec![path], |left| {
            Change::Created(left.into_iter().next().unwrap_or_default())
        }),
        Change::Copied(paths) => trash_again(entry, paths, Change::Copied),
        Change::Renamed { from, to } => match revert_one_move(entry, &from, &to) {
            Ok(()) => Reverted::done(Change::Renamed { from: to, to: from }),
            Err(why) => Reverted::stopped(Change::Renamed { from, to }, why),
        },
        Change::Moved(pairs) => revert_moves(entry, pairs),
        Change::Both(first, second) => revert_both(entry, *first, *second),
        Change::Elsewhere(change) => revert_elsewhere(entry, change),
        Change::Attributes {
            path,
            before,
            after,
        } => match super::arrange::put_back(&path, &after, &before) {
            Ok(true) => Reverted::done(Change::Attributes {
                path,
                before: after,
                after: before,
            }),
            Ok(false) => Reverted {
                error: Some(failed(&path, CHANGED)),
                ..Reverted::default()
            },
            Err(error) => {
                let why = Stopped::Blocked(error);
                let change = Change::Attributes {
                    path,
                    before,
                    after,
                };
                Reverted::stopped(change, why)
            }
        },
        Change::Trashed(ids) => {
            let (result, left) = super::trash::put_back_for(&ids, WalkFor::Files);
            Reverted {
                opposite: (!result.created.is_empty())
                    .then(|| Change::Copied(result.created.iter().map(PathBuf::from).collect())),
                left: (!left.is_empty()).then_some(Change::Trashed(left)),
                error: result
                    .failed
                    .into_iter()
                    .next()
                    .map(|failure| failure.error),
            }
        }
    }
}

fn revert_both(entry: &Entry, first: Change, second: Change) -> Reverted {
    let part = |change| {
        revert(&Entry {
            change,
            ..entry.clone()
        })
    };
    let both = |first, second| Change::Both(Box::new(first), Box::new(second));
    let one = part(first);
    if let Some(left) = one.left {
        return Reverted {
            left: Some(both(left, second)),
            ..one
        };
    }
    if one.opposite.is_none() {
        // Everything changed since and stays, so nothing comes back beside it.
        return one;
    }
    let other = part(second);
    Reverted {
        opposite: match (other.opposite, one.opposite) {
            (Some(other), Some(one)) => Some(both(other, one)),
            (other, one) => other.or(one),
        },
        left: other.left,
        error: one.error.or(other.error),
    }
}

fn revert_elsewhere(entry: &Entry, change: Elsewhere) -> Reverted {
    let undone = elsewhere::revert(change, &|path| {
        entry.unchanged(path, true).map_err(|why| match why {
            Stopped::Stale(error) => (error, false),
            Stopped::Blocked(error) => (error, true),
        })
    });
    let kept = |change: Elsewhere| (!change.is_empty()).then_some(Change::Elsewhere(change));
    Reverted {
        opposite: kept(undone.opposite),
        left: kept(undone.left),
        error: undone.error,
    }
}

fn trash_again(
    entry: &Entry,
    paths: Vec<PathBuf>,
    keep: impl Fn(Vec<PathBuf>) -> Change,
) -> Reverted {
    let (mut same, mut left, mut first_error) = (Vec::new(), Vec::new(), None);
    for path in paths {
        match entry.unchanged(&path, true) {
            Ok(()) => same.push(path),
            Err(Stopped::Stale(error)) => {
                first_error.get_or_insert(error);
            }
            Err(Stopped::Blocked(error)) => {
                first_error.get_or_insert(error);
                left.push(path);
            }
        }
    }
    let (trashed, failures) = super::trash::trash_for(&same, WalkFor::Files);
    left.extend(failures.iter().map(|failure| PathBuf::from(&failure.path)));
    Reverted {
        opposite: (!trashed.is_empty())
            .then(|| Change::Trashed(trashed.into_iter().map(|item| item.id).collect())),
        left: (!left.is_empty()).then(|| keep(left)),
        error: first_error.or(failures.into_iter().next().map(|failure| failure.error)),
    }
}

/// Undoes or redoes the newest change. An error says what stayed as it was; whatever else the
/// change held was still undone, and shows in the state the window asks for next.
pub(crate) fn step(window: &str, undoing: bool) -> Result<UndoState, String> {
    let taken = {
        let mut windows = windows();
        let stacks = windows.entry(window.to_owned()).or_default();
        if undoing {
            stacks.undo.pop()
        } else {
            stacks.redo.pop()
        }
    };
    let Some(entry) = taken else {
        return Ok(state_of(window));
    };
    let reverted = revert(&entry);
    let label = entry.label;
    let opposite = reverted.opposite.map(|change| Entry::new(label, change));
    let stuck = opposite.is_none();
    let gives_way = stuck && entry.stuck;
    let left = reverted.left.map(|change| Entry {
        change,
        stuck: stuck && !gives_way,
        ..entry
    });
    {
        let mut windows = windows();
        let stacks = windows.entry(window.to_owned()).or_default();
        let (from, to) = if undoing {
            (&mut stacks.undo, &mut stacks.redo)
        } else {
            (&mut stacks.redo, &mut stacks.undo)
        };
        match left {
            Some(entry) if gives_way => from.insert(0, entry),
            left => from.extend(left),
        }
        to.extend(opposite);
    }
    match reverted.error {
        Some(error) => Err(error),
        None => Ok(state_of(window)),
    }
}

#[cfg(all(test, unix))]
#[path = "undo_tests.rs"]
mod undo_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn renamed(n: usize) -> Change {
        Change::Renamed {
            from: PathBuf::from(format!("/a/{n}")),
            to: PathBuf::from(format!("/b/{n}")),
        }
    }

    #[test]
    fn the_stack_keeps_the_last_fifty_and_names_the_newest() {
        let mut stacks = Stacks::default();
        assert_eq!(stacks.state(), UndoState::default());
        for n in 0..60 {
            stacks.record(Entry::new("Rename", renamed(n)));
        }
        stacks.record(Entry::new("Move", Change::Moved(Vec::new())));
        assert_eq!(stacks.undo.len(), MOST);
        assert_eq!(stacks.undo[0].change, renamed(11));
        assert_eq!(stacks.state().undo.as_deref(), Some("Undo Move"));
        assert_eq!(stacks.state().redo, None);
    }

    #[test]
    fn a_new_change_clears_redo() {
        let mut stacks = Stacks::default();
        stacks.redo.push(Entry::new("Rename", renamed(1)));
        assert_eq!(stacks.state().redo.as_deref(), Some("Redo Rename"));
        stacks.record(Entry::new("Copy", Change::Copied(Vec::new())));
        assert!(stacks.redo.is_empty());
    }

    #[test]
    fn each_window_keeps_its_own_stack() {
        let one = format!("test-{}", uuid::Uuid::new_v4());
        let two = format!("test-{}", uuid::Uuid::new_v4());
        record(&one, "Rename", renamed(1));
        assert_eq!(state_of(&one).undo.as_deref(), Some("Undo Rename"));
        assert_eq!(state_of(&two), UndoState::default());
    }

    #[test]
    fn a_failed_undo_keeps_its_entry_and_never_replaces() {
        let root = tempfile::tempdir().expect("temp folder");
        let root = ::files::fs::canonicalize(root.path()).expect("real path");
        let (from, to) = (root.join("old.txt"), root.join("new.txt"));
        ::files::fs::write(&from, b"someone else").expect("write");
        ::files::fs::write(&to, b"renamed").expect("write");
        let window = format!("test-{}", uuid::Uuid::new_v4());
        record(
            &window,
            "Rename",
            Change::Renamed {
                from: from.clone(),
                to: to.clone(),
            },
        );
        assert!(step(&window, true).is_err());
        assert_eq!(state_of(&window).undo.as_deref(), Some("Undo Rename"));
        assert_eq!(::files::fs::read(&from).expect("read"), b"someone else");
        assert_eq!(::files::fs::read(&to).expect("read"), b"renamed");
        ::files::fs::remove_file(&from).expect("remove");
        assert!(step(&window, true).is_ok());
        assert_eq!(::files::fs::read(&from).expect("read"), b"renamed");
        assert_eq!(state_of(&window).redo.as_deref(), Some("Redo Rename"));
    }
}

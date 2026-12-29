// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors) and Spacedrive (Apache-2.0,
// Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Copy and Move into a folder, as Finder does them. The names already there (`conflicts`) are
//! answered first with Replace, Keep both or Skip, then a `files.transfer` job on Misty's queue
//! does the work: it plans every item (how, its final name, its size), then carries the plan out
//! one item at a time and saves where it got to.
//!
//! What keeps a file from being lost, in the order it happens (`settle.rs` has the parts):
//! - A copy is made under a hidden name of its own and takes the final one only once it is whole,
//!   so a stopped or failed copy leaves nothing there. Paused, or interrupted by quitting, it goes
//!   on from the part it made, after checking that part still matches the original.
//! - Replace trashes the old item only when the new one is whole, on the drive and has its name
//!   (`swap.rs`), and puts it back if the new one can't take it.
//! - A move on one drive is a rename that never replaces. Across drives the copy is written out to
//!   its drive and compared with the original byte for byte, and only what was compared is removed.
//! - Nothing goes into itself, whichever way its path is spelled.
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use misty_core::files::{
    disk::{
        fs_files, place,
        settle::{self, Checked},
        walk::{self, WalkFor},
        CheckedDir,
    },
    Access,
};
use misty_core::jobs::{Interrupt, Job, JobContext, JobError, JobFuture, Unit};
use serde::{Deserialize, Serialize};

use super::entry::{files_entry_for, FileEntry};
use super::listing::io_text;
use super::swap::{aside_name, Swap};
use super::undo::{self, Change};
use super::unfinished::{self, Unfinished};
use super::{asked_path, asked_paths, display_name, failed, files_gate, gated, person_window};

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub path: String,
    pub error: String,
    /// Tells an error another computer has a code for from the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
}

impl Failure {
    pub fn new(path: &Path, error: impl std::fmt::Display) -> Self {
        Self {
            path: path.display().to_string(),
            error: failed(path, error),
            code: None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct TransferResult {
    pub created: Vec<String>,
    pub failed: Vec<Failure>,
    pub cancelled: bool,
}

#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub source: String,
    pub existing: FileEntry,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Resolution {
    Replace,
    KeepBoth,
    Skip,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum TransferOp {
    Copy,
    Move,
}

fn first_free(
    dir: &Path,
    name: &str,
    look: impl Fn(&Path) -> io::Result<std::fs::Metadata>,
) -> PathBuf {
    let free = |candidate: &PathBuf| {
        matches!(
            look(candidate),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        )
    };
    place::keep_both_names(name)
        .map(|candidate| dir.join(candidate))
        .find(free)
        .unwrap_or_else(|| dir.join(format!("{name} {}", uuid::Uuid::new_v4())))
}

#[cfg(test)]
fn keep_both_name(dir: &Path, name: &str) -> PathBuf {
    first_free(dir, name, |path| {
        misty_core::files::disk::fs_disk::symlink_metadata(path)
    })
}

#[cfg(unix)]
pub(crate) fn cross_device(error: &io::Error) -> bool {
    error.raw_os_error() == Some(libc::EXDEV)
}

#[cfg(windows)]
pub(crate) fn cross_device(error: &io::Error) -> bool {
    error.raw_os_error() == Some(17)
}

#[cfg(unix)]
pub(crate) fn same_volume(source: &Path, dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (files_gate::stat(source), fs_files::metadata(dir)) {
        (Ok(source), Ok(dir)) => source.dev() == dir.dev(),
        _ => false,
    }
}

#[cfg(windows)]
pub(crate) fn same_volume(source: &Path, dir: &Path) -> bool {
    let drive = |path: &Path| {
        path.components()
            .next()
            .map(|first| first.as_os_str().to_string_lossy().to_lowercase())
    };
    drive(source).is_some() && drive(source) == drive(dir)
}

fn tree_size(path: &Path, cx: &JobContext) -> u64 {
    walk::tree_size_checked(path, WalkFor::Files, &|| cx.cancelled())
        .map(|(bytes, _)| bytes)
        .unwrap_or(0)
}

pub(crate) fn conflicts(sources: &[PathBuf], dir: &Path) -> Result<Vec<Conflict>, String> {
    let target =
        files_gate::dir(dir, Access::Read).map_err(|error| failed(dir, io_text(&error)))?;
    let mut found = Vec::new();
    for source in sources {
        let Ok((parent, name)) = files_gate::parent(source, Access::Read) else {
            continue;
        };
        if files_gate::same_folder(&parent, &target) {
            continue;
        }
        if files_gate::holds(&target, &name).unwrap_or(false) {
            if let Ok(existing) = files_entry_for(&target.path().join(&name)) {
                found.push(Conflict {
                    source: source.display().to_string(),
                    existing,
                });
            }
        }
    }
    Ok(found)
}

/// Copies one item under a hidden name, then gives it the first of `names` that is free. Nothing is
/// left behind when it fails or is stopped, or when anything inside couldn't be copied.
pub(crate) fn copy_whole(
    source: &Path,
    dir: &Path,
    names: impl Iterator<Item = OsString>,
    progress: &mut dyn FnMut(u64, &Path) -> bool,
) -> io::Result<PathBuf> {
    let target = files_gate::dir(dir, Access::Write)?;
    let made = Unfinished::new(dir);
    let skipped = copy_to(source, dir, made.name(), progress)?;
    if let Some((path, why)) = skipped.first() {
        return Err(io::Error::other(format!("{}: {why}", display_name(path))));
    }
    take_name(&target, made.name(), &target, names).map(|name| dir.join(name))
}

/// Moves one item to another drive under exactly that name. When it fails, the original is whole
/// where it was.
pub(crate) fn move_across(source: &Path, dir: &Path, name: &OsStr) -> io::Result<()> {
    let target = files_gate::dir(dir, Access::Write)?;
    if files_gate::holds(&target, name)? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let made = Unfinished::new(dir);
    let mut goes_on = || true;
    let skipped = copy_to(source, dir, made.name(), &mut |_, _| true)?;
    if let Some((path, why)) = skipped.first() {
        return Err(io::Error::other(format!("{}: {why}", display_name(path))));
    }
    settle::flush_tree(made.path(), WalkFor::Files, &mut goes_on)?;
    let checked = settle::check_copy(source, made.path(), WalkFor::Files, &mut goes_on)?;
    place::rename_new(&target, made.name(), &target, name)?;
    settle::flush_folder(&target)?;
    let removed = settle::remove_checked(source, WalkFor::Files, &checked)?;
    match removed.left.first() {
        Some((path, why)) => Err(io::Error::other(format!(
            "It was copied, but {} couldn't be removed: {why}",
            display_name(path)
        ))),
        None => Ok(()),
    }
}

type Skipped = Vec<(PathBuf, String)>;

fn copy_to(
    source: &Path,
    dir: &Path,
    held: &OsStr,
    progress: &mut dyn FnMut(u64, &Path) -> bool,
) -> io::Result<Skipped> {
    let outcome = walk::copy_tree_resumable(source, dir, held, WalkFor::Files, true, progress)?;
    if outcome.cancelled {
        return Err(gated::cancelled());
    }
    Ok(outcome.skipped)
}

fn take_name(
    from: &CheckedDir,
    held: &OsStr,
    target: &CheckedDir,
    names: impl Iterator<Item = OsString>,
) -> io::Result<OsString> {
    for name in names {
        match place::rename_new(from, held, target, &name) {
            Ok(()) => return Ok(name),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Every name like this one is taken.",
    ))
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub(crate) enum How {
    Rename,
    Copy,
    CopyThenRemove,
    Beside,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Step {
    pub(crate) source: PathBuf,
    pub(crate) name: OsString,
    pub(crate) how: How,
    pub(crate) replace: bool,
    pub(crate) size: u64,
    #[serde(default)]
    pub(crate) dir: Option<PathBuf>,
    /// What the original was when the move was planned, so that it is known again in its new place
    /// if Misty stops before noting that it moved.
    #[serde(default)]
    pub(crate) identity: Option<String>,
}

/// How far the item being carried has got, so a restart goes on from there.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
enum Phase {
    #[default]
    Working,
    /// About to take this name. If what held it is gone, it already did.
    Landing { name: OsString },
    /// In its place. A move across drives still has to remove the original.
    Landed { path: PathBuf },
}

/// Paces how often the plan is saved, since a plan of thousands of items is slow to write.
#[derive(Default)]
struct Saved {
    at: Option<Instant>,
    took: Duration,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct TransferJob {
    op: TransferOp,
    window: String,
    sources: Vec<PathBuf>,
    dir: PathBuf,
    resolutions: HashMap<String, Resolution>,
    planned: bool,
    steps: Vec<Step>,
    next: usize,
    #[serde(default)]
    phase: Phase,
    /// Names the copies in the making, so they are found again after a restart.
    mark: String,
    done_before: u64,
    result: TransferResult,
    moved: Vec<(PathBuf, PathBuf)>,
    copied: Vec<PathBuf>,
    /// What was replaced, by its id in the Trash.
    #[serde(default)]
    replaced: Vec<String>,
    #[serde(default)]
    trash_after: Vec<PathBuf>,
    #[serde(default)]
    title: Option<String>,
    #[serde(skip)]
    saved: Saved,
    #[cfg(test)]
    #[serde(skip)]
    pub(super) before_landing: Option<fn(&Path, &Path)>,
}

impl TransferJob {
    pub(crate) fn new(
        op: TransferOp,
        window: &str,
        sources: Vec<PathBuf>,
        dir: PathBuf,
        resolutions: HashMap<String, Resolution>,
    ) -> Self {
        Self {
            op,
            window: window.to_owned(),
            sources,
            dir,
            resolutions,
            planned: false,
            steps: Vec::new(),
            next: 0,
            phase: Phase::Working,
            mark: uuid::Uuid::new_v4().simple().to_string(),
            done_before: 0,
            result: TransferResult::default(),
            moved: Vec::new(),
            copied: Vec::new(),
            replaced: Vec::new(),
            trash_after: Vec::new(),
            title: None,
            saved: Saved::default(),
            #[cfg(test)]
            before_landing: None,
        }
    }

    pub(crate) fn planned(
        window: &str,
        title: String,
        dir: PathBuf,
        steps: Vec<Step>,
        trash_after: Vec<PathBuf>,
    ) -> Self {
        let mut job = Self::new(TransferOp::Move, window, Vec::new(), dir, HashMap::new());
        job.planned = true;
        job.steps = steps;
        job.trash_after = trash_after;
        job.title = Some(title);
        job
    }

    fn step_dir(&self, step: &Step) -> PathBuf {
        step.dir.clone().unwrap_or_else(|| self.dir.clone())
    }

    fn held(&self) -> OsString {
        format!(".misty-{}-{}.part", self.mark, self.next).into()
    }

    fn target_for(&self, step: &Step) -> io::Result<CheckedDir> {
        let dir = self.step_dir(step);
        if step.dir.is_some() {
            super::arrange::ensure_dir(&dir)?;
        }
        files_gate::dir(&dir, Access::Write)
    }

    /// Saves where the job is. Nothing depends on it having worked: a job picked up from an older
    /// state does its last step again, and every step checks what is really there.
    fn save(&mut self, cx: &JobContext) {
        let due = self
            .saved
            .at
            .is_none_or(|at| at.elapsed() > self.saved.took * 20);
        if due {
            self.save_now(cx);
        }
    }

    fn save_now(&mut self, cx: &JobContext) {
        let started = Instant::now();
        let _ = cx.checkpoint(&*self);
        self.saved = Saved {
            at: Some(Instant::now()),
            took: started.elapsed(),
        };
    }

    fn trash_emptied(&mut self) {
        let emptied: Vec<PathBuf> = std::mem::take(&mut self.trash_after)
            .into_iter()
            .filter(|folder| super::arrange::holds_no_files(folder))
            .collect();
        if emptied.is_empty() {
            return;
        }
        let (trashed, failures) = super::trash::trash_for(&emptied, WalkFor::Files);
        self.result.failed.extend(failures);
        if !trashed.is_empty() {
            undo::record(
                &self.window,
                "Move to Trash",
                Change::Trashed(trashed.into_iter().map(|item| item.id).collect()),
            );
        }
    }

    fn plan(&mut self, cx: &JobContext) -> io::Result<()> {
        let target = files_gate::dir(&self.dir, Access::Write)?;
        let access = match self.op {
            TransferOp::Copy => Access::Read,
            TransferOp::Move => Access::Write,
        };
        let mut total = 0u64;
        for source in self.sources.clone() {
            if cx.cancelled() {
                return Err(gated::cancelled());
            }
            let found = files_gate::parent(&source, access).and_then(|(parent, name)| {
                if place::sits_in(&target, &parent, &name) {
                    return Err(goes_inside_itself(&name));
                }
                Ok((parent, name))
            });
            let (parent, name) = match found {
                Ok(found) => found,
                Err(error) => {
                    self.result
                        .failed
                        .push(Failure::new(&source, io_text(&error)));
                    continue;
                }
            };
            let beside = files_gate::same_folder(&parent, &target);
            if beside && self.op == TransferOp::Move {
                continue;
            }
            let mut name = name;
            let mut replace = false;
            if !beside && files_gate::holds(&target, &name)? {
                match self.resolutions.get(&source.display().to_string()) {
                    Some(Resolution::Skip) => continue,
                    // It wasn't there when the person was asked.
                    None => {
                        self.result.failed.push(Failure::new(&source, NAME_TAKEN));
                        continue;
                    }
                    Some(Resolution::KeepBoth) => {
                        let free = first_free(target.path(), &name.to_string_lossy(), |path| {
                            fs_files::symlink_metadata(path)
                        });
                        name = free.file_name().map(OsStr::to_owned).unwrap_or(name);
                    }
                    Some(Resolution::Replace) => replace = true,
                }
            }
            let how = match self.op {
                TransferOp::Copy if beside => How::Beside,
                TransferOp::Copy => How::Copy,
                TransferOp::Move if same_volume(&source, target.path()) => How::Rename,
                TransferOp::Move => How::CopyThenRemove,
            };
            let size = if how == How::Rename {
                0
            } else {
                tree_size(&source, cx)
            };
            total += size;
            let identity = match how {
                How::Rename => settle::identity(&source, WalkFor::Files).ok().flatten(),
                _ => None,
            };
            self.steps.push(Step {
                source,
                name,
                how,
                replace,
                size,
                dir: None,
                identity,
            });
        }
        self.planned = true;
        cx.set_total(total, Unit::Bytes);
        Ok(())
    }

    /// Whether the step takes the place of an item that is there now. One this job put there itself
    /// is kept, and the two get different names.
    fn replaces(&self, step: &Step, target: &CheckedDir) -> io::Result<bool> {
        if !step.replace {
            return Ok(false);
        }
        let there = self.step_dir(step).join(&step.name);
        if self
            .swap(step, &there, target, (target, &step.name))
            .begun()?
        {
            return Ok(true);
        }
        if !files_gate::holds(target, &step.name)? {
            return Ok(false);
        }
        // Most disks take two names that differ only in case for one.
        let fold = |path: &str| path.to_lowercase();
        let there = fold(&there.to_string_lossy());
        if self.result.created.iter().any(|made| fold(made) == there) {
            return Ok(false);
        }
        let (parent, _) = files_gate::parent(&step.source, Access::Read)?;
        if place::sits_in(&parent, target, &step.name) {
            return Err(io::Error::other(
                "An item can't replace the folder it is in.",
            ));
        }
        Ok(true)
    }

    fn swap<'a>(
        &self,
        step: &'a Step,
        existing: &'a Path,
        target: &'a CheckedDir,
        (from, held): (&'a CheckedDir, &'a OsStr),
    ) -> Swap<'a> {
        Swap {
            existing,
            target,
            name: &step.name,
            from,
            held,
            aside: aside_name(&format!("{}-{}", self.mark, self.next)),
            who: WalkFor::Files,
        }
    }

    /// Where a move on one drive already put the item, when Misty stopped before noting it.
    fn already_moved(&self, step: &Step, target: &CheckedDir) -> io::Result<Option<PathBuf>> {
        let Some(was) = &step.identity else {
            return Ok(None);
        };
        let dir = self.step_dir(step);
        for name in files_gate::names_like(&step.name.to_string_lossy()) {
            if !files_gate::holds(target, OsStr::new(&name))? {
                break;
            }
            let path = dir.join(&name);
            if settle::identity(&path, WalkFor::Files)?.as_ref() == Some(was) {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    /// Gives what `held` names in `from` its final name in the step's folder.
    fn land(
        &mut self,
        step: &Step,
        target: &CheckedDir,
        (from, held): (&CheckedDir, &OsStr),
        cx: &JobContext,
    ) -> io::Result<PathBuf> {
        let dir = self.step_dir(step);
        let existing = dir.join(&step.name);
        let swap = self.swap(step, &existing, target, (from, held));
        if step.replace && swap.begun()? {
            self.replaced.push(swap.replace()?);
            return Ok(existing);
        }
        if let Phase::Landing { name } = &self.phase {
            if !files_gate::holds(from, held)? && files_gate::holds(target, name)? {
                return Ok(dir.join(name));
            }
        }
        if self.replaces(step, target)? {
            self.phase = Phase::Landing {
                name: step.name.clone(),
            };
            self.save_now(cx);
            let _ = super::versions::keep_for_files(&existing, "files");
            self.replaced.push(swap.replace()?);
            return Ok(existing);
        }
        let wanted = step.name.to_string_lossy().into_owned();
        let names: Box<dyn Iterator<Item = OsString> + '_> = if step.how == How::Beside {
            Box::new(super::ops::copy_names(
                wanted.clone(),
                files_gate::is_dir(&step.source),
            ))
        } else {
            let more = place::keep_both_names(&wanted).map(OsString::from);
            Box::new(std::iter::once(step.name.clone()).chain(more))
        };
        for (tried, name) in names.enumerate() {
            self.phase = Phase::Landing { name: name.clone() };
            // The note must never name an item that was there before for the copy.
            if tried == 0 {
                self.save(cx);
            } else {
                self.save_now(cx);
            }
            match take_name(from, held, target, std::iter::once(name)) {
                Ok(name) => return Ok(dir.join(name)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("Every name like this one is taken."))
    }

    /// Makes the copy under its hidden name. A copy the old item or the original will be given up
    /// for is written out to its drive, and one the original will be removed for is compared too.
    fn make_copy(
        &mut self,
        step: &Step,
        how: How,
        target: &CheckedDir,
        held: &OsStr,
        cx: &JobContext,
    ) -> io::Result<Option<Checked>> {
        let replaces = self.replaces(step, target)?;
        let item = display_name(&step.source);
        let dir = self.step_dir(step);
        let skipped = copy_to(&step.source, &dir, held, &mut |bytes, _| {
            cx.advance(bytes, Some(&item));
            !cx.cancelled()
        })?;
        if !skipped.is_empty() {
            for (path, why) in &skipped {
                self.result.failed.push(Failure::new(path, why));
            }
            return if replaces {
                Err(io::Error::other(
                    "Some of it couldn't be copied, so the item there wasn't replaced.",
                ))
            } else {
                Ok(None)
            };
        }
        let made = dir.join(held);
        let removes = how == How::CopyThenRemove;
        let mut goes_on = || !cx.cancelled();
        if replaces || removes {
            settle::flush_tree(&made, WalkFor::Files, &mut goes_on)?;
        }
        removes
            .then(|| settle::check_copy(&step.source, &made, WalkFor::Files, &mut goes_on))
            .transpose()
    }

    /// Removes the original of a move across drives, now that its copy is in place.
    fn remove_original(
        &mut self,
        step: &Step,
        path: &Path,
        checked: Option<Checked>,
        cx: &JobContext,
    ) -> io::Result<()> {
        let checked = match checked {
            Some(checked) => Ok(checked),
            None => match files_gate::stat(&step.source) {
                // It was removed just before Misty stopped. Without its folder, its drive may only
                // be away.
                Err(error)
                    if error.kind() == io::ErrorKind::NotFound
                        && files_gate::parent(&step.source, Access::Read).is_ok() =>
                {
                    self.note_moved(step, path);
                    return Ok(());
                }
                _ => {
                    settle::check_copy(&step.source, path, WalkFor::Files, &mut || !cx.cancelled())
                }
            },
        };
        let removed = checked
            .and_then(|checked| settle::remove_checked(&step.source, WalkFor::Files, &checked));
        match removed {
            Err(error) if files_gate::is_cancel(&error) => return Err(error),
            Err(error) => {
                self.result
                    .failed
                    .push(Failure::new(&step.source, io_text(&error)));
                self.note_copied(path);
            }
            Ok(removed) if removed.left.is_empty() => self.note_moved(step, path),
            Ok(removed) => {
                for (left, why) in &removed.left {
                    self.result.failed.push(Failure::new(left, why));
                }
                if removed.removed == 0 {
                    self.note_copied(path);
                } else {
                    // Part of it is only in the new place now, so undoing it as a copy would trash
                    // the one there is. It stays, with no undo.
                    super::search::note_added(path);
                    self.result.created.push(path.display().to_string());
                }
            }
        }
        Ok(())
    }

    fn note_moved(&mut self, step: &Step, path: &Path) {
        super::search::note_renamed(&step.source, path);
        self.moved.push((step.source.clone(), path.to_path_buf()));
        self.result.created.push(path.display().to_string());
    }

    fn note_copied(&mut self, path: &Path) {
        super::search::note_added(path);
        self.copied.push(path.to_path_buf());
        self.result.created.push(path.display().to_string());
    }

    fn carry_out(&mut self, step: &Step, cx: &JobContext) -> io::Result<()> {
        if let Phase::Landed { path } = self.phase.clone() {
            return self.remove_original(step, &path, None, cx);
        }
        let target = self.target_for(step)?;
        let mut how = step.how;
        if how == How::Rename {
            let (parent, name) = files_gate::parent(&step.source, Access::Write)?;
            let there = self.step_dir(step).join(&step.name);
            let waiting = self.swap(step, &there, &target, (&parent, &name)).begun()?;
            if !waiting && !files_gate::holds(&parent, &name)? {
                if let Some(path) = self.already_moved(step, &target)? {
                    self.note_moved(step, &path);
                    return Ok(());
                }
            }
            match self.land(step, &target, (&parent, &name), cx) {
                Ok(path) => {
                    cx.advance(0, Some(&display_name(&step.source)));
                    self.note_moved(step, &path);
                    return Ok(());
                }
                Err(error) if cross_device(&error) => {
                    self.phase = Phase::Working;
                    how = How::CopyThenRemove;
                }
                Err(error) => return Err(error),
            }
        }
        let held = self.held();
        let landed =
            matches!(self.phase, Phase::Landing { .. }) && !files_gate::holds(&target, &held)?;
        let checked = if landed {
            None
        } else {
            self.phase = Phase::Working;
            self.save(cx);
            self.make_copy(step, how, &target, &held, cx)?
        };
        #[cfg(test)]
        if let Some(hook) = self.before_landing {
            hook(&step.source, &target.path().join(&held));
        }
        let path = self.land(step, &target, (&target, &held), cx)?;
        let removes = how == How::CopyThenRemove && (landed || checked.is_some());
        if !removes {
            self.note_copied(&path);
            return Ok(());
        }
        self.phase = Phase::Landed { path: path.clone() };
        settle::flush_folder(&target)?;
        self.save_now(cx);
        self.remove_original(step, &path, checked, cx)
    }

    fn work(&mut self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        if !self.planned {
            if let Err(error) = self.plan(cx) {
                if let Some(stop) = stopped(cx, &error) {
                    // The next try plans again from the start.
                    self.steps.clear();
                    self.result = TransferResult::default();
                    return Err(stop);
                }
                return Err(JobError::failed(failed(&self.dir, io_text(&error))));
            }
            cx.checkpoint(&*self)?;
        } else {
            let total = self.steps.iter().map(|step| step.size).sum();
            cx.set_total(total, Unit::Bytes);
            cx.set_done(self.done_before, None);
        }
        while self.next < self.steps.len() {
            if let Some(interrupt) = cx.interrupted() {
                if interrupt == Interrupt::Cancel {
                    self.give_up();
                }
                return Err(JobError::Interrupted(interrupt));
            }
            let step = self.steps[self.next].clone();
            if let Err(error) = self.carry_out(&step, cx) {
                if let Some(stop) = stopped(cx, &error) {
                    if matches!(stop, JobError::Interrupted(Interrupt::Cancel)) {
                        self.give_up();
                    }
                    return Err(stop);
                }
                self.clear(&step);
                self.result
                    .failed
                    .push(Failure::new(&step.source, io_text(&error)));
            }
            self.next += 1;
            // Done again after a crash, a move whose original is gone would count as failed.
            let removed = matches!(self.phase, Phase::Landed { .. });
            self.phase = Phase::Working;
            self.done_before = self.done_before.saturating_add(step.size);
            cx.set_done(self.done_before, None);
            if step.replace || removed {
                self.save_now(cx);
            } else {
                self.save(cx);
            }
        }
        self.record();
        self.trash_emptied();
        serde_json::to_value(&self.result).map_err(JobError::failed)
    }

    /// Takes away the unfinished copy of the step in hand. One that already has its final name is
    /// whole, so it stays and counts as a copy.
    fn clear(&mut self, step: &Step) {
        if let Phase::Landed { path } = &self.phase {
            let path = path.clone();
            self.note_copied(&path);
            return;
        }
        let dir = self.step_dir(step);
        let existing = dir.join(&step.name);
        let target = files_gate::dir(&dir, Access::Write);
        if step.replace && target.is_err() && matches!(self.phase, Phase::Landing { .. }) {
            let aside = aside_name(&format!("{}-{}", self.mark, self.next));
            self.result.failed.push(Failure::new(
                &existing,
                format!(
                    "Its folder can't be opened now. If it isn't there later, look in the hidden \
                     folder {} beside it.",
                    aside.to_string_lossy()
                ),
            ));
        }
        if let (true, Ok(target)) = (step.replace, target) {
            let held = self.held();
            let source = files_gate::parent(&step.source, Access::Write).ok();
            let from = match &source {
                Some((parent, name)) if step.how == How::Rename => (parent, name.as_os_str()),
                _ => (&target, held.as_os_str()),
            };
            self.swap(step, &existing, &target, from).abandon();
        }
        unfinished::clear_part(&dir.join(self.held()));
    }

    fn give_up(&mut self) {
        if let Some(step) = self.steps.get(self.next).cloned() {
            self.clear(&step);
        }
        self.phase = Phase::Working;
        self.result.cancelled = true;
        self.record();
    }

    fn record(&mut self) {
        let copied = std::mem::take(&mut self.copied);
        let moved = std::mem::take(&mut self.moved);
        // What was replaced comes back with the change that is undone last.
        let mut replaced = std::mem::take(&mut self.replaced);
        for (label, change) in [
            (
                "Copy",
                (!copied.is_empty()).then_some(Change::Copied(copied)),
            ),
            ("Move", (!moved.is_empty()).then_some(Change::Moved(moved))),
        ] {
            let Some(change) = change else { continue };
            let change = if replaced.is_empty() {
                change
            } else {
                let back = Change::Trashed(std::mem::take(&mut replaced));
                Change::Both(Box::new(change), Box::new(back))
            };
            undo::record(&self.window, label, change);
        }
    }
}

const NAME_TAKEN: &str = "Something with that name is there now, so it was left where it is.";

fn goes_inside_itself(name: &OsStr) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{} can't go inside itself.", name.to_string_lossy()),
    )
}

fn stopped(cx: &JobContext, error: &io::Error) -> Option<JobError> {
    if !files_gate::is_cancel(error) {
        return None;
    }
    cx.interrupted().map(JobError::Interrupted)
}

impl Job for TransferJob {
    const KIND: &'static str = "files.transfer";
    const MAX_RUNNING: usize = 2;

    fn label(&self) -> String {
        if let Some(title) = &self.title {
            return title.clone();
        }
        let verb = match self.op {
            TransferOp::Copy => "Copying",
            TransferOp::Move => "Moving",
        };
        let what = match self.sources.as_slice() {
            [one] => format!("\u{201c}{}\u{201d}", display_name(one)),
            many => format!("{} items", many.len()),
        };
        format!("{verb} {what} to {}", display_name(&self.dir))
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move { tokio::task::block_in_place(|| self.work(cx)) })
    }

    fn abandon(&mut self) {
        self.give_up();
    }
}

#[tauri::command]
pub async fn files_transfer(
    webview: tauri::Webview,
    op: TransferOp,
    sources: Vec<String>,
    dir: String,
    resolutions: HashMap<String, Resolution>,
    op_id: String,
) -> Result<TransferResult, String> {
    person_window(&webview)?;
    let dir = asked_path(&dir)?;
    let sources = asked_paths(&sources)?;
    let job = TransferJob::new(op, webview.label(), sources, dir, resolutions);
    super::jobs::run_transfer(&op_id, job).await
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod transfer_tests;

#[cfg(all(test, unix))]
#[path = "transfer_safety_tests.rs"]
mod transfer_safety_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_both_finds_the_first_free_name() {
        let dir = tempfile::tempdir().expect("temp folder");
        let dir = dir.path();
        misty_core::files::fs::write(dir.join("photo.jpg"), b"x").unwrap();
        misty_core::files::fs::write(dir.join("photo 2.jpg"), b"x").unwrap();
        assert_eq!(keep_both_name(dir, "photo.jpg"), dir.join("photo 3.jpg"));
        assert_eq!(keep_both_name(dir, "notes.txt"), dir.join("notes 2.txt"));
    }
}

// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors) and Spacedrive (Apache-2.0,
// Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Copy and Move into a folder, as Finder does them: first the names already there
//! (`files_conflicts`), which the person answers with Replace, Keep both or Skip, then the work
//! itself, a `files.transfer` job on Misty's background queue. The job plans every item up front
//! (its strategy, its final name, its size), then carries the plan out one item at a time, saving
//! where it got to after each one. A move on one drive is a rename that never replaces; across
//! drives it is a checked copy, then the original goes. A copy is a clone on APFS, and links are
//! copied as links. Paused, or interrupted by quitting Misty, a copy picks up where it stopped:
//! folders already made are entered, finished files are kept and a half-written file continues
//! from its last byte. Replace moves the item that was there to the Trash first, so nothing is
//! lost. Nothing goes into itself.
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use jobs::{Interrupt, Job, JobContext, JobError, JobFuture, Unit};

use file_access::disk::{fs_disk, place, walk, CheckedDir};
use file_access::Access;
use serde::{Deserialize, Serialize};

use super::entry::{entry_for, FileEntry};
use super::listing::io_text;
use super::undo::{self, Change};
use super::{asked_path, asked_paths, display_name, failed, gated, person_window};

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub path: String,
    pub error: String,
}

impl Failure {
    pub fn new(path: &Path, error: impl std::fmt::Display) -> Self {
        Self {
            path: path.display().to_string(),
            error: failed(path, error),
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

pub fn keep_both_name(dir: &Path, name: &str) -> PathBuf {
    let free = |candidate: &PathBuf| {
        matches!(
            fs_disk::symlink_metadata(candidate),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        )
    };
    place::keep_both_names(name)
        .map(|candidate| dir.join(candidate))
        .find(free)
        .unwrap_or_else(|| dir.join(format!("{name} {}", uuid::Uuid::new_v4())))
}

#[cfg(unix)]
fn cross_device(error: &io::Error) -> bool {
    error.raw_os_error() == Some(libc::EXDEV)
}

#[cfg(windows)]
fn cross_device(error: &io::Error) -> bool {
    error.raw_os_error() == Some(17)
}

#[cfg(unix)]
pub(crate) fn same_volume(source: &Path, dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (gated::stat(source), fs_disk::metadata(dir)) {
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
    walk::tree_size_checked(path, walk::WalkFor::Person, &|| cx.cancelled())
        .map(|(bytes, _)| bytes)
        .unwrap_or(0)
}

fn same_folder(a: &CheckedDir, b: &CheckedDir) -> bool {
    let fold = |path: &Path| {
        if cfg!(target_os = "macos") {
            path.to_string_lossy().to_lowercase()
        } else {
            path.to_string_lossy().into_owned()
        }
    };
    fold(a.path()) == fold(b.path())
}

pub(crate) fn conflicts(sources: &[PathBuf], dir: &Path) -> Result<Vec<Conflict>, String> {
    let target = gated::dir(dir, Access::Read, walk::WalkFor::Person)
        .map_err(|error| failed(dir, io_text(&error)))?;
    let mut found = Vec::new();
    for source in sources {
        let Ok((parent, name)) = gated::parent(source, Access::Read) else {
            continue;
        };
        if same_folder(&parent, &target) {
            continue;
        }
        if gated::holds(&target, &name).unwrap_or(false) {
            if let Ok(existing) = entry_for(&target.path().join(&name)) {
                found.push(Conflict {
                    source: source.display().to_string(),
                    existing,
                });
            }
        }
    }
    Ok(found)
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
    started: bool,
    done_before: u64,
    result: TransferResult,
    moved: Vec<(PathBuf, PathBuf)>,
    copied: Vec<PathBuf>,
    #[serde(default)]
    trash_after: Vec<PathBuf>,
    #[serde(default)]
    title: Option<String>,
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
            started: false,
            done_before: 0,
            result: TransferResult::default(),
            moved: Vec::new(),
            copied: Vec::new(),
            trash_after: Vec::new(),
            title: None,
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

    fn target(&self) -> io::Result<CheckedDir> {
        gated::dir(&self.dir, Access::Write, walk::WalkFor::Person)
    }

    fn target_for(&self, step: &Step) -> io::Result<CheckedDir> {
        let dir = self.step_dir(step);
        if step.dir.is_some() {
            super::arrange::ensure_dir(&dir)?;
        }
        gated::dir(&dir, Access::Write, walk::WalkFor::Person)
    }

    fn trash_emptied(&mut self) {
        let emptied: Vec<PathBuf> = std::mem::take(&mut self.trash_after)
            .into_iter()
            .filter(|folder| super::arrange::holds_no_files(folder))
            .collect();
        if emptied.is_empty() {
            return;
        }
        let (trashed, _) = super::trash::trash_paths(&emptied);
        if !trashed.is_empty() {
            undo::record(
                &self.window,
                "Move to Trash",
                Change::Trashed(trashed.into_iter().map(|item| item.id).collect()),
            );
        }
    }

    fn plan(&mut self, cx: &JobContext) -> io::Result<()> {
        let target = self.target()?;
        let access = match self.op {
            TransferOp::Copy => Access::Read,
            TransferOp::Move => Access::Write,
        };
        let mut total = 0u64;
        for source in self.sources.clone() {
            if cx.cancelled() {
                return Err(gated::cancelled());
            }
            let (parent, name) = match gated::parent(&source, access) {
                Ok(found) => found,
                Err(error) => {
                    self.result
                        .failed
                        .push(Failure::new(&source, io_text(&error)));
                    continue;
                }
            };
            if same_folder(&parent, &target) {
                if self.op == TransferOp::Copy {
                    let size = tree_size(&source, cx);
                    total += size;
                    self.steps.push(Step {
                        source,
                        name,
                        how: How::Beside,
                        replace: false,
                        size,
                        dir: None,
                    });
                }
                continue;
            }
            let mut name = name;
            let mut replace = false;
            if gated::holds(&target, &name)? {
                match self.resolutions.get(&source.display().to_string()) {
                    None | Some(Resolution::Skip) => continue,
                    Some(Resolution::KeepBoth) => {
                        let free = keep_both_name(target.path(), &name.to_string_lossy());
                        name = free.file_name().map(OsStr::to_owned).unwrap_or(name);
                    }
                    Some(Resolution::Replace) => replace = true,
                }
            }
            let how = match self.op {
                TransferOp::Move if same_volume(&source, target.path()) => How::Rename,
                TransferOp::Move => How::CopyThenRemove,
                TransferOp::Copy => How::Copy,
            };
            let size = if how == How::Rename {
                0
            } else {
                tree_size(&source, cx)
            };
            total += size;
            self.steps.push(Step {
                source,
                name,
                how,
                replace,
                size,
                dir: None,
            });
        }
        self.planned = true;
        cx.set_total(total, Unit::Bytes);
        Ok(())
    }

    fn replace_existing(&self, step: &Step) -> io::Result<()> {
        let dir = self.step_dir(step);
        let existing = dir.join(&step.name);
        if step.source.starts_with(&existing) || dir.starts_with(&step.source) {
            return Err(io::Error::other(
                "An item can't replace the folder it is in.",
            ));
        }
        let _ = super::versions::keep(&existing, "files");
        let (_, failures) = super::trash::trash_paths(std::slice::from_ref(&existing));
        match failures.into_iter().next() {
            Some(failure) => Err(io::Error::other(failure.error)),
            None => Ok(()),
        }
    }

    fn rename(&self, step: &Step, target: &CheckedDir) -> io::Result<Option<PathBuf>> {
        let (parent, name) = gated::parent(&step.source, Access::Write)?;
        let landed = match place::rename_new(&parent, &name, target, &step.name) {
            Ok(()) => step.name.clone(),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                place::rename_keep_both(&parent, &name, target, &step.name)?
            }
            Err(error) => return Err(error),
        };
        Ok(Some(target.path().join(landed)))
    }

    fn copy(&self, step: &Step, cx: &JobContext) -> io::Result<(PathBuf, Vec<(PathBuf, String)>)> {
        let item = display_name(&step.source);
        let progress = &mut |bytes: u64, _: &Path| {
            cx.advance(bytes, Some(&item));
            !cx.cancelled()
        };
        let dir = self.step_dir(step);
        if step.how == How::Beside {
            let (path, outcome) = super::ops::copy_beside(&step.source, &dir, progress)?;
            if outcome.cancelled {
                return Err(gated::cancelled());
            }
            return Ok((path, outcome.skipped));
        }
        let outcome = walk::copy_tree_resumable(
            &step.source,
            &dir,
            &step.name,
            walk::WalkFor::Person,
            self.started,
            progress,
        )?;
        if outcome.cancelled {
            return Err(gated::cancelled());
        }
        Ok((dir.join(&step.name), outcome.skipped))
    }

    fn carry_out(&mut self, step: &Step, cx: &JobContext) -> io::Result<()> {
        let target = self.target_for(step)?;
        if step.replace && !self.started && gated::holds(&target, &step.name)? {
            self.replace_existing(step)?;
        }
        let mut how = step.how;
        let mut placed = None;
        if how == How::Rename {
            match self.rename(step, &target) {
                Ok(path) => {
                    cx.advance(0, Some(&display_name(&step.source)));
                    placed = path.map(|path| (path, Vec::new()));
                }
                Err(error) if cross_device(&error) => how = How::CopyThenRemove,
                Err(error) => return Err(error),
            }
        }
        if placed.is_none() {
            self.started = true;
            cx.checkpoint(&*self).map_err(io::Error::other)?;
            let (path, skipped) = self.copy(step, cx)?;
            if how == How::CopyThenRemove && skipped.is_empty() {
                if !super::arrange::same_bytes(&step.source, &path)? {
                    return Err(io::Error::other(
                        "The copy didn't match the original, so the original was kept.",
                    ));
                }
                walk::remove_tree_checked(&step.source, walk::WalkFor::Person, &mut |_| true)?;
            }
            placed = Some((path, skipped));
        }
        let Some((path, skipped)) = placed else {
            return Ok(());
        };
        for (skipped_path, why) in &skipped {
            self.result.failed.push(Failure::new(skipped_path, why));
        }
        let whole_move = self.op == TransferOp::Move && skipped.is_empty();
        if whole_move {
            super::search::note_renamed(&step.source, &path);
            self.moved.push((step.source.clone(), path.clone()));
        } else {
            super::search::note_added(&path);
            self.copied.push(path.clone());
        }
        self.result.created.push(path.display().to_string());
        Ok(())
    }

    fn work(&mut self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        if !self.planned {
            if let Err(error) = self.plan(cx) {
                return Err(stopped(cx, &error)
                    .unwrap_or_else(|| JobError::failed(failed(&self.dir, io_text(&error)))));
            }
            cx.checkpoint(&*self)?;
        } else {
            let total = self.steps.iter().map(|step| step.size).sum();
            cx.set_total(total, Unit::Bytes);
            cx.set_done(self.done_before, None);
        }
        while self.next < self.steps.len() {
            if let Some(interrupt) = cx.interrupted() {
                return Err(JobError::Interrupted(interrupt));
            }
            let step = self.steps[self.next].clone();
            match self.carry_out(&step, cx) {
                Ok(()) => {}
                Err(error) => {
                    if let Some(stop) = stopped(cx, &error) {
                        if matches!(stop, JobError::Interrupted(Interrupt::Cancel)) {
                            self.abandon(&step);
                            self.result.cancelled = true;
                            self.record();
                        }
                        return Err(stop);
                    }
                    self.result
                        .failed
                        .push(Failure::new(&step.source, io_text(&error)));
                }
            }
            self.next += 1;
            self.started = false;
            self.done_before = self.done_before.saturating_add(step.size);
            cx.set_done(self.done_before, None);
            cx.checkpoint(&*self)?;
        }
        self.record();
        self.trash_emptied();
        serde_json::to_value(&self.result).map_err(JobError::failed)
    }

    fn abandon(&self, step: &Step) {
        if !self.started || step.how == How::Rename || step.how == How::Beside {
            return;
        }
        let partial = self.step_dir(step).join(&step.name);
        let _ = walk::remove_tree_checked(&partial, walk::WalkFor::Person, &mut |_| true);
    }

    fn record(&mut self) {
        if !self.copied.is_empty() {
            undo::record(
                &self.window,
                "Copy",
                Change::Copied(std::mem::take(&mut self.copied)),
            );
        }
        if !self.moved.is_empty() {
            undo::record(
                &self.window,
                "Move",
                Change::Moved(std::mem::take(&mut self.moved)),
            );
        }
    }
}

fn stopped(cx: &JobContext, error: &io::Error) -> Option<JobError> {
    if !gated::is_cancel(error) {
        return None;
    }
    Some(JobError::Interrupted(
        cx.interrupted().unwrap_or(Interrupt::Cancel),
    ))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_both_finds_the_first_free_name() {
        let dir = tempfile::tempdir().expect("temp folder");
        let dir = dir.path();
        file_access::fs::write(dir.join("photo.jpg"), b"x").unwrap();
        file_access::fs::write(dir.join("photo 2.jpg"), b"x").unwrap();
        assert_eq!(keep_both_name(dir, "photo.jpg"), dir.join("photo 3.jpg"));
        assert_eq!(keep_both_name(dir, "notes.txt"), dir.join("notes 2.txt"));
    }
}

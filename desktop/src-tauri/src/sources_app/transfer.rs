//! Copies and moves with cloud storage or a server at one end or both, as `sources.transfer` jobs
//! on Misty's background queue beside `files.transfer`, so they show in the same Transfers list and
//! pause, resume and stop the same way. `plan` looks at everything first, `copy` carries the bytes
//! and `land` gives what was made its name.
//!
//! What keeps a file from being lost:
//! - What goes over is made under a hidden name beside where it belongs and takes its own once it
//!   is whole, so one that stops or fails leaves both sides as they were. A bucket can't rename, so
//!   there each file appears under its own name, whole, and goes again if its folder isn't
//!   finished.
//! - Every copy is confirmed: its size, and its checksum where the storage gives one, for the file
//!   read as well as the one made.
//! - Nothing is written over. An item that is replaced goes to a trash first, and comes back when
//!   the new one can't take its name.
//! - A move inside one storage is the storage's own. Between places the originals go last, and only
//!   if they are still exactly what was copied: to the Trash here, to a storage's own trash, and
//!   for good where a storage has none.
mod copy;
mod land;
mod plan;

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use misty_core::jobs::{Interrupt, Job, JobContext, JobError, JobFuture, Unit};
use misty_core::sources::{
    bytes::{ByteProvider, Stat},
    cloud::{CloudProvider, CloudSwap},
    store,
};

use super::items::storage_of;
use super::*;
use crate::files::files_gate;
use crate::files::transfer::{Failure, Resolution, TransferOp, TransferResult};
use crate::files::undo::{self, Change};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "direction")]
pub enum Direction {
    Download {
        source: String,
        paths: Vec<String>,
        dir: String,
    },
    Upload {
        source: String,
        folder: String,
        paths: Vec<String>,
    },
    /// From one storage to another, or within one.
    Between {
        source: String,
        paths: Vec<String>,
        to: String,
        folder: String,
    },
}

/// One file or folder to carry.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Step {
    from: String,
    /// Where it is made: a path in the storage, or one below the folder on this computer.
    to: String,
    size: u64,
    folder: bool,
    /// The version this copies, so a change part way is noticed.
    was: Stat,
    /// What was made of it in a storage.
    made: Option<Stat>,
    /// How many items of its folder come before it whose names some places take for this one.
    twins: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum Stage {
    Copying,
    /// About to take its name, or stopped while it did.
    Landing,
    Landed,
}

/// One item that was picked, with all that is in it.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Group {
    from: String,
    was: Stat,
    /// The path it gets, as `Step::to`.
    to: String,
    /// Where it is until it gets it: a hidden name, the same as `to` where files land one by one,
    /// and the item itself in a move inside one storage.
    build: String,
    /// Its steps end before this one.
    end: usize,
    replaces: Option<Stat>,
    /// Any name like its own will do when that is taken.
    any_name: bool,
    /// Everything in it was copied.
    whole: bool,
    stage: Stage,
    swap: Option<CloudSwap>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct SourceTransferJob {
    direction: Direction,
    op: TransferOp,
    /// The answers about names that are taken. Without any, both items are kept.
    resolutions: Option<HashMap<String, Resolution>>,
    window: String,
    label: String,
    /// Names what this makes on this computer, so it is found again after a restart.
    mark: String,
    planned: bool,
    steps: Vec<Step>,
    groups: Vec<Group>,
    next: usize,
    group: usize,
    done_before: u64,
    result: TransferResult,
    /// Folders that couldn't be made, as `Step::to`. Nothing in them is tried.
    shut: Vec<String>,
    /// A half-written file a paused run left, to go on with or to clear away.
    part: Option<PathBuf>,
    /// What a move put in this computer's Trash.
    trashed: Vec<String>,
}

/// The storages a transfer reaches, open for as long as it runs.
struct Ends {
    reader: Option<Arc<dyn ByteProvider>>,
    from: Option<Arc<CloudProvider>>,
    to: Option<Arc<CloudProvider>>,
}

impl Ends {
    fn of(direction: &Direction) -> Result<Self, String> {
        let open = |id: &str| storage_of(id).map(|(_, storage)| Arc::new(storage));
        Ok(match direction {
            Direction::Download { source, .. } => {
                let place = source_named(source)?;
                if place.local_root().is_some() {
                    Self {
                        reader: Some(bytes::direct_provider_for(&place).map_err(text)?),
                        from: None,
                        to: None,
                    }
                } else {
                    let from = open(source)?;
                    Self {
                        reader: Some(from.clone()),
                        from: Some(from),
                        to: None,
                    }
                }
            }
            Direction::Upload { source, .. } => Self {
                reader: None,
                from: None,
                to: Some(open(source)?),
            },
            Direction::Between { source, to, .. } => {
                let from = open(source)?;
                Self {
                    reader: Some(from.clone()),
                    to: Some(if to == source {
                        from.clone()
                    } else {
                        open(to)?
                    }),
                    from: Some(from),
                }
            }
        })
    }

    fn reader(&self) -> Result<&dyn ByteProvider, JobError> {
        self.reader
            .as_deref()
            .ok_or_else(|| fail("There's nothing to read there."))
    }

    fn to(&self) -> Result<&CloudProvider, JobError> {
        self.to
            .as_deref()
            .ok_or_else(|| fail("There's nowhere to put it."))
    }
}

fn fail(error: impl std::fmt::Display) -> JobError {
    JobError::failed(error)
}

fn remote_at(folder: &str, name: &str) -> String {
    let folder = folder.trim_matches('/');
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

/// Why a job was asked to stop, when that is what an error says.
fn stopped(error: &JobError) -> Option<Interrupt> {
    match error {
        JobError::Interrupted(why) => Some(*why),
        _ => None,
    }
}

impl SourceTransferJob {
    #[cfg(test)]
    pub(crate) fn new(direction: Direction) -> Result<Self, String> {
        Self::with(direction, TransferOp::Copy, None, "")
    }

    pub(crate) fn with(
        direction: Direction,
        op: TransferOp,
        resolutions: Option<HashMap<String, Resolution>>,
        window: &str,
    ) -> Result<Self, String> {
        let (Direction::Download { paths, source, .. }
        | Direction::Upload { paths, source, .. }
        | Direction::Between { paths, source, .. }) = &direction;
        let place = source_named(source)?;
        if op == TransferOp::Move
            && !matches!(direction, Direction::Upload { .. })
            && place.local_root().is_some()
        {
            return Err("That place is changed in its own folder on this computer.".into());
        }
        let what = match paths.as_slice() {
            [one] => format!("\u{201c}{}\u{201d}", store::name_of(one)),
            many => format!("{} items", many.len()),
        };
        let verb = match op {
            TransferOp::Copy => "Copying",
            TransferOp::Move => "Moving",
        };
        let place = place.name;
        let label = match &direction {
            Direction::Download { .. } => format!("{verb} {what} from {place}"),
            Direction::Upload { .. } => format!("{verb} {what} to {place}"),
            Direction::Between { source, to, .. } if to == source => {
                format!("{verb} {what} in {place}")
            }
            Direction::Between { to, .. } => {
                let to = source_named(to)?.name;
                format!("{verb} {what} from {place} to {to}")
            }
        };
        Ok(Self {
            direction,
            op,
            resolutions,
            window: window.to_owned(),
            label,
            mark: uuid::Uuid::new_v4().simple().to_string(),
            planned: false,
            steps: Vec::new(),
            groups: Vec::new(),
            next: 0,
            group: 0,
            done_before: 0,
            result: TransferResult::default(),
            shut: Vec::new(),
            part: None,
            trashed: Vec::new(),
        })
    }

    fn leave_out(&mut self, path: impl std::fmt::Display, error: impl std::fmt::Display) {
        self.result.failed.push(Failure {
            path: path.to_string(),
            error: error.to_string(),
            code: None,
        });
    }

    /// Whether a path is in a folder that couldn't be made.
    fn is_shut_off(&self, path: &str) -> bool {
        self.shut.iter().any(|folder| {
            path.strip_prefix(folder.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
    }

    /// Whether this is a move the storage does itself.
    fn moves_inside(&self) -> bool {
        self.op == TransferOp::Move
            && matches!(&self.direction, Direction::Between { source, to, .. } if source == to)
    }

    fn save(&self, cx: &JobContext) -> Result<(), JobError> {
        cx.checkpoint(self)
    }

    async fn carry_group(&mut self, cx: &JobContext, ends: &Ends) -> Result<(), JobError> {
        if self.groups[self.group].stage == Stage::Copying {
            cx.check()?;
            if !self.copy_steps(cx, ends).await? {
                self.clear(ends).await;
                return Ok(());
            }
            cx.check()?;
        }
        if self.groups[self.group].stage != Stage::Landed {
            self.land(cx, ends).await?;
        }
        self.finish_group(ends).await;
        Ok(())
    }

    /// Copies what is in one item. Answers whether there is something to give a name.
    async fn copy_steps(&mut self, cx: &JobContext, ends: &Ends) -> Result<bool, JobError> {
        let at = self.group;
        let end = self.groups[at].end;
        let first = self.first_step();
        while self.next < end {
            let step = self.steps[self.next].clone();
            let copied = match self.is_shut_off(&step.to) {
                // Saying it of the folder says it of all that is in it.
                true => Ok(()),
                false => self.copy_step(cx, ends, &step).await,
            };
            match copied {
                Ok(()) => {}
                Err(error) if stopped(&error).is_some() => return Err(error),
                Err(error) => {
                    self.groups[at].whole = false;
                    self.leave_out(&step.from, error);
                    if self.next == first {
                        return Ok(false);
                    }
                    if step.folder {
                        self.shut.push(step.to.clone());
                    }
                }
            }
            self.done_before += step.size;
            self.next += 1;
            cx.set_done(self.done_before, None);
            self.save(cx)?;
        }
        let group = &self.groups[at];
        if group.whole || group.replaces.is_none() {
            return Ok(true);
        }
        let from = group.from.clone();
        self.leave_out(from, plan::NOT_REPLACED);
        Ok(false)
    }

    async fn work(&mut self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        let ends = Ends::of(&self.direction).map_err(fail)?;
        if self.planned {
            cx.set_total(self.steps.iter().map(|step| step.size).sum(), Unit::Bytes);
            cx.set_done(self.done_before, None);
        } else if let Err(error) = self.plan(cx, &ends).await {
            cx.check()?;
            return Err(fail(error));
        }
        while self.group < self.groups.len() {
            let done = self.carry_group(cx, &ends).await;
            match done.as_ref().err().map(stopped) {
                None => {}
                Some(Some(Interrupt::Cancel)) => {
                    self.clear(&ends).await;
                    self.result.cancelled = true;
                    break;
                }
                Some(Some(_)) => {
                    self.save(cx)?;
                    return done.map(|()| serde_json::Value::Null);
                }
                Some(None) => {
                    self.clear(&ends).await;
                    if let Err(error) = done {
                        let from = self.groups[self.group].from.clone();
                        self.leave_out(from, error);
                    }
                }
            }
            self.next = self.groups[self.group].end;
            self.done_before = self.steps[..self.next].iter().map(|step| step.size).sum();
            self.group += 1;
            cx.set_done(self.done_before, None);
            self.save(cx)?;
        }
        self.record();
        self.refresh();
        serde_json::to_value(&self.result).map_err(JobError::failed)
    }

    /// Notes for Undo what a move put in the Trash here.
    fn record(&mut self) {
        if !self.trashed.is_empty() {
            let trashed = std::mem::take(&mut self.trashed);
            undo::record(&self.window, "Move to Trash", Change::Trashed(trashed));
        }
    }

    /// Has the places that changed looked through again.
    fn refresh(&self) {
        let moved = self.op == TransferOp::Move;
        let touched = match &self.direction {
            Direction::Download { source, .. } if moved => vec![source],
            Direction::Download { .. } => return,
            Direction::Upload { source, .. } => vec![source],
            Direction::Between { source, to, .. } if moved && source != to => vec![source, to],
            Direction::Between { to, .. } => vec![to],
        };
        for source in touched {
            if let Ok(source) = source_named(source) {
                let _ = index::changed(&source);
            }
        }
        changed();
    }
}

impl Job for SourceTransferJob {
    const KIND: &'static str = "sources.transfer";
    const MAX_RUNNING: usize = 2;

    fn label(&self) -> String {
        self.label.clone()
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(self.work(cx))
    }

    fn abandon(&mut self) {
        self.record();
        self.clear_here();
        if self.group < self.groups.len() && !matches!(self.direction, Direction::Download { .. }) {
            let mut left = self.clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(ends) = Ends::of(&left.direction) {
                    left.clear(&ends).await;
                    left.refresh();
                }
            });
        }
    }
}

fn asked(paths: &[String]) -> Result<Vec<String>, String> {
    Ok(crate::files::asked_paths(paths)?
        .into_iter()
        .map(|path| path.display().to_string())
        .collect())
}

/// Copies or moves between this computer and the person's places, or between those. Without
/// `resolutions` a name that is taken keeps both items; with them, one that isn't in there is left
/// where it is.
#[tauri::command]
pub async fn sources_transfer(
    webview: tauri::Webview,
    direction: Direction,
    op_id: String,
    op: Option<TransferOp>,
    resolutions: Option<HashMap<String, Resolution>>,
) -> Result<TransferResult, String> {
    person_window(&webview)?;
    let mut answers = resolutions;
    let direction = match direction {
        Direction::Download { source, paths, dir } => Direction::Download {
            source,
            paths,
            dir: asked_path(&dir)?.display().to_string(),
        },
        Direction::Upload {
            source,
            folder,
            paths,
        } => {
            let named = asked(&paths)?;
            // The page's answers go by the paths it sent.
            answers = answers.map(|answers| {
                paths
                    .iter()
                    .zip(&named)
                    .filter_map(|(sent, path)| Some((path.clone(), *answers.get(sent)?)))
                    .collect()
            });
            Direction::Upload {
                source,
                folder,
                paths: named,
            }
        }
        between => between,
    };
    let op = op.unwrap_or(TransferOp::Copy);
    let job = SourceTransferJob::with(direction, op, answers, webview.label())?;
    crate::files::jobs::run_transfer(&op_id, job).await
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "transfer_move_tests.rs"]
mod move_tests;

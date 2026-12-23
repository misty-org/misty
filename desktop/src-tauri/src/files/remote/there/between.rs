//! Copies and moves files between two of the person's computers, as one job here whichever two they
//! are. The server passes the parts on and keeps nothing. When this computer is one end, the work
//! of that end is done right here; otherwise this job only starts both ends and follows them. The
//! end that receives says when an item is there and whole, and only then does a move put the
//! original in the Trash. A stop, or quitting Misty, ends the item on its way at both ends, and each
//! clears what it had half made.
use std::{
    cell::Cell,
    collections::HashMap,
    ffi::OsStr,
    future::Future,
    path::PathBuf,
    time::{Duration, Instant},
};

use ::files::{disk::walk::WalkFor, Access};
use jobs::{Job, JobContext, JobError, JobFuture, Unit};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::super::{
    expected::code_of,
    link::{stopped_as, Ended, Link},
    ops::{receive, ReceiveInput},
    send::{item_at, Item, SendJob},
    work::{job_error, Busy, QUIET, QUIT},
};
use super::{
    ask::{pieces, signed_in, Ask, AskError},
    paths::{joined, name_of, parent_of},
    undo::{binned, ids_of, keep, made_there, Elsewhere, Made, Moved},
    wait, within,
};
use crate::files::{
    asked_path, asked_paths,
    entry::files_entry_for,
    failed, files_gate,
    jobs::run_transfer,
    listing::io_text,
    person_window,
    transfer::{Conflict, Failure, Resolution, TransferOp, TransferResult},
    trash,
};
use crate::server_api::{Parts, Server};

const LOOK_EVERY: Duration = Duration::from_millis(100);
const POLL_EVERY: Duration = Duration::from_millis(700);
/// How long a computer may be out of reach before a copy it is part of is given up here.
const PATIENCE: Duration = Duration::from_secs(120);
/// A quit waits only a few seconds for this.
const STOP_WAIT: Duration = Duration::from_secs(3);
const STAMP_WAIT: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct End {
    pub(super) device: String,
    pub(super) name: String,
}

/// What came of it, and which of the originals it is about.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Carried {
    #[serde(flatten)]
    pub(super) result: TransferResult,
    /// The sources that are there now, whole.
    pub(super) done: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct BetweenJob {
    pub(super) op: TransferOp,
    /// The window whose Undo list it goes on. None for an agent, and for a file only looked at.
    pub(super) window: Option<String>,
    /// None is this computer.
    pub(super) from: Option<End>,
    pub(super) to: Option<End>,
    pub(super) sources: Vec<String>,
    pub(super) dir: String,
    pub(super) answers: HashMap<String, Resolution>,
    pub(super) agent: Option<String>,
    /// Gone after a restart, and so is what was on its way.
    #[serde(skip)]
    pub(super) server: Option<Server>,
}

/// Why an item didn't get there, and whether the next one is still tried.
enum Stop {
    Item(Trouble),
    All(Ended),
}

/// One item's own trouble, with the code when it has one that tells it from the others.
#[derive(Debug)]
struct Trouble {
    error: String,
    code: Option<String>,
}

impl Trouble {
    fn with(self, path: String) -> Failure {
        Failure {
            path,
            error: self.error,
            code: self.code,
        }
    }
}

impl From<String> for Trouble {
    fn from(error: String) -> Self {
        Self {
            code: code_of(&error).map(str::to_owned),
            error,
        }
    }
}

impl From<AskError> for Trouble {
    fn from(error: AskError) -> Self {
        Self {
            // "failed" says nothing that the words don't.
            code: Some(error.code).filter(|code| code != "failed"),
            error: error.message,
        }
    }
}

impl Stop {
    fn item(error: String) -> Self {
        Self::Item(error.into())
    }
}

impl From<AskError> for Stop {
    fn from(error: AskError) -> Self {
        if error.of_item() {
            Self::Item(error.into())
        } else {
            Self::All(Ended::Failed(error.message))
        }
    }
}

/// What a job on another computer came to.
struct Came {
    created: Vec<String>,
    error: Option<Trouble>,
}

struct Run<'a> {
    job: &'a BetweenJob,
    cx: &'a JobContext,
    server: Server,
    from: Option<Ask>,
    to: Option<Ask>,
    carried: Carried,
    change: Elsewhere,
    made_there: Vec<String>,
    /// The bytes of all items begun so far, and of those that ended.
    total: Cell<u64>,
    past: u64,
}

impl Run<'_> {
    fn stopped(&self) -> Result<(), Stop> {
        stopped_as(self.cx).map_or(Ok(()), |ended| Err(Stop::All(ended)))
    }

    /// Waits for `work`, or until the person stops the job.
    fn until<T>(&self, work: impl Future<Output = T>) -> Result<T, Stop> {
        wait(async {
            tokio::pin!(work);
            loop {
                self.stopped()?;
                if let Ok(done) = tokio::time::timeout(LOOK_EVERY, &mut work).await {
                    return Ok(done);
                }
            }
        })
    }

    /// Waits for something whose outcome has to be known. Once the person stops the job, or Misty
    /// quits, it gets only a moment more: the other computer goes on, and says no more about it.
    fn held<T>(&self, work: impl Future<Output = T>) -> Result<T, Stop> {
        wait(async {
            tokio::pin!(work);
            let mut since = None;
            loop {
                if let Ok(done) = tokio::time::timeout(LOOK_EVERY, &mut work).await {
                    return Ok(done);
                }
                if let Some(ended) = stopped_as(self.cx) {
                    if since.get_or_insert_with(Instant::now).elapsed() >= STOP_WAIT {
                        return Err(Stop::All(ended));
                    }
                }
            }
        })
    }

    fn begun(&mut self, size: u64) {
        self.past = self.total.get();
        self.grown(size);
        self.cx.set_done(self.past, None);
    }

    fn grown(&self, size: u64) {
        self.total.set(self.past.saturating_add(size));
        self.cx.set_total(self.total.get(), Unit::Bytes);
    }

    /// Follows a job on another computer to its end. It goes on there while it can't be reached.
    fn follow(&self, ask: &Ask, job: &str) -> Result<Came, Stop> {
        let mut heard = Instant::now();
        loop {
            match self.until(ask.call("files.jobs", json!({ "ids": [job] })))? {
                Ok(rows) => {
                    heard = Instant::now();
                    let row = &rows[0];
                    if let Some(came) = self.came(row)? {
                        return Ok(came);
                    }
                    let count =
                        |key: &str| self.past.saturating_add(row[key].as_u64().unwrap_or(0));
                    if count("total") > self.total.get() {
                        self.grown(count("total") - self.past);
                    }
                    self.cx.set_done(count("done").min(self.total.get()), None);
                }
                Err(error) if error.passing() && heard.elapsed() < PATIENCE => {}
                Err(error) => return Err(error.into()),
            }
            self.until(tokio::time::sleep(POLL_EVERY))?;
        }
    }

    fn came(&self, row: &Value) -> Result<Option<Came>, Stop> {
        let created = row["created"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|path| path.as_str().map(str::to_owned))
            .collect();
        match row["state"].as_str() {
            Some("queued" | "running" | "paused") => Ok(None),
            Some("completed") => Ok(Some(Came {
                created,
                error: None,
            })),
            Some("cancelled") => Err(Stop::All(Ended::StoppedThere)),
            Some("failed") => Ok(Some(Came {
                created,
                error: Some(Trouble {
                    error: row["error"]
                        .as_str()
                        .unwrap_or("It couldn't be copied.")
                        .to_owned(),
                    code: row["code"].as_str().map(str::to_owned),
                }),
            })),
            _ => Err(Stop::item(
                "Misty on the other computer closed before this finished. Try again.".to_owned(),
            )),
        }
    }

    /// Why the sending end stopped, when it was that end. The other one only knows that it did.
    fn sender_said(&self, job: &str) -> Option<String> {
        let ask = self.from.as_ref()?;
        // It ends the transfer a moment before its own job is over.
        wait(within(STOP_WAIT, async {
            loop {
                let rows = ask.call("files.jobs", json!({ "ids": [job] })).await.ok()?;
                let row = &rows[0];
                match row["state"].as_str() {
                    Some("queued" | "running" | "paused") => {
                        tokio::time::sleep(LOOK_EVERY * 3).await;
                    }
                    Some("failed") => return row["error"].as_str().map(str::to_owned),
                    _ => return None,
                }
            }
        }))?
    }

    /// Ends one item at both ends. Ending the transfer is enough, and the rest makes it quicker.
    fn end(&self, transfer: &str, sending: &str, receiving: &str) {
        let parts = Parts::new(self.server.clone(), transfer);
        wait(within(STOP_WAIT, async {
            if let Ok(parts) = parts {
                let _ = parts.end().await;
            }
            stop_job(self.to.as_ref(), receiving).await;
            stop_job(self.from.as_ref(), sending).await;
        }));
    }

    fn device(end: &Option<Ask>) -> Result<String, Stop> {
        match end {
            Some(ask) => Ok(ask.device.clone()),
            None => own_device().map_err(|error| Stop::All(Ended::Failed(error))),
        }
    }

    fn open(&self) -> Result<String, Stop> {
        let (from, to) = (Self::device(&self.from)?, Self::device(&self.to)?);
        match self.until(self.server.open_transfer(&from, &to))? {
            Ok(id) => Ok(id),
            Err(refused) => {
                let ask = self.to.as_ref().or(self.from.as_ref());
                let error = match ask {
                    Some(ask) => wait(ask.said(refused)).message,
                    None => refused.message,
                };
                Err(Stop::All(Ended::Failed(error)))
            }
        }
    }

    /// Takes one item across. What it is called there, or None when it was passed over.
    fn carry(&mut self, source: &str) -> Result<Option<String>, Stop> {
        let transfer = self.open()?;
        let (mut sending, mut receiving) = (String::new(), String::new());
        let stop = match self.carry_through(source, &transfer, &mut sending, &mut receiving) {
            Ok(landed) => return Ok(landed),
            Err(stop) => stop,
        };
        self.end(&transfer, &sending, &receiving);
        if matches!(stop, Stop::All(Ended::StoppedThere)) && !sending.is_empty() {
            if let Some(error) = self.sender_said(&sending) {
                return Err(Stop::item(error));
            }
        }
        Err(stop)
    }

    fn carry_through(
        &mut self,
        source: &str,
        transfer: &str,
        sending: &mut String,
        receiving: &mut String,
    ) -> Result<Option<String>, Stop> {
        let (item, real) = match &self.from {
            None => {
                let path = asked_path(source).map_err(Stop::item)?;
                item_at(&path).map_err(Stop::item)?
            }
            Some(ask) => {
                let args = json!({ "transfer": transfer, "path": source });
                let answer = self.until(ask.call("files.send", args))??;
                *sending = answer["job"].as_str().unwrap_or_default().to_owned();
                let item: Item = serde_json::from_value(answer).map_err(|_| {
                    Stop::item("The other computer's answer made no sense. Try again.".to_owned())
                })?;
                (item, PathBuf::new())
            }
        };
        self.begun(item.size);
        let answer = self.job.answers.get(source).copied();
        let input = ReceiveInput {
            transfer: transfer.to_owned(),
            into: self.job.dir.clone(),
            name: item.name.clone(),
            folder: item.folder,
            size: item.size,
            modified_ms: item.modified_ms,
            // Something that took the name since the person was asked is never replaced.
            conflict: answer.unwrap_or(Resolution::KeepBoth).into(),
            expected: None,
        };
        let Some(to) = &self.to else {
            return self.take(input);
        };
        let args = serde_json::to_value(&input).map_err(|error| Stop::item(error.to_string()))?;
        let answer = self.until(to.call("files.receive", args))??;
        *receiving = answer["job"].as_str().unwrap_or_default().to_owned();
        if self.from.is_none() {
            self.give(&item, real, transfer, to, receiving)?;
        }
        let came = self.follow(to, receiving)?;
        match came.error {
            Some(error) => Err(Stop::Item(error)),
            None => Ok(came.created.into_iter().next()),
        }
    }

    /// This computer receives.
    fn take(&self, input: ReceiveInput) -> Result<Option<String>, Stop> {
        let parts = Parts::new(self.server.clone(), &input.transfer).map_err(Stop::item)?;
        let job =
            receive(input, self.server.clone(), self.job.agent.is_some()).map_err(Stop::item)?;
        let link = Link::new(parts, self.cx, QUIET);
        let landed = job.carry(&link).map_err(one_or_all)?;
        Ok(landed.map(|path| path.display().to_string()))
    }

    /// This computer sends. When that breaks off, the end that receives may know why.
    fn give(
        &self,
        item: &Item,
        real: PathBuf,
        transfer: &str,
        to: &Ask,
        receiving: &str,
    ) -> Result<(), Stop> {
        let parts = Parts::new(self.server.clone(), transfer).map_err(Stop::item)?;
        let agent = self.job.agent.is_some();
        let job = SendJob::new(self.server.clone(), transfer, real, item, agent);
        let link = Link::new(parts, self.cx, QUIET);
        match job.carry(&link) {
            Ok(()) => Ok(()),
            Err(Ended::StoppedThere) => {
                let error = self.follow(to, receiving)?.error;
                Err(error.map_or(Stop::All(Ended::StoppedThere), Stop::Item))
            }
            Err(ended) => Err(one_or_all(ended)),
        }
    }

    /// Puts the original in the Trash, once its copy is there and whole.
    fn clear(&mut self, source: &str) {
        let left = |error: String| Failure {
            path: source.to_owned(),
            error: format!(
                "{} was copied, but the original couldn't be put in the Trash. {error}",
                name_of(source)
            ),
            code: None,
        };
        let Some(ask) = &self.from else {
            let Ok(path) = asked_path(source) else { return };
            let (trashed, failures) = trash::trash_for(&[path], WalkFor::Files);
            let ids = trashed.into_iter().map(|item| item.id).collect();
            self.change.binned.extend(binned(None, ids));
            let failure = failures.into_iter().next();
            self.carried
                .result
                .failed
                .extend(failure.map(|failure| left(failure.error)));
            return;
        };
        // Whether it is in the Trash has to be known.
        match self.held(ask.call("files.trash", json!({ "paths": [source] }))) {
            Err(_) => {}
            Ok(Ok(trashed)) => {
                let ids = ids_of(&trashed);
                self.change.binned.extend(binned(Some(&ask.device), ids));
            }
            Ok(Err(error)) => self.carried.result.failed.push(left(error.message)),
        }
    }

    fn across(&mut self) -> Result<(), Ended> {
        let job = self.job;
        for source in &job.sources {
            match self.stopped().and_then(|()| self.carry(source)) {
                Ok(created) => {
                    // A name that was taken and stays leaves the original where it is, too.
                    if let Some(path) = created {
                        match &self.to {
                            Some(_) => self.made_there.push(path.clone()),
                            None => self.change.made.push(Made {
                                device: None,
                                path: path.clone(),
                                seen: None,
                            }),
                        }
                        self.carried.result.created.push(path);
                        self.carried.done.push(source.clone());
                        if job.op == TransferOp::Move {
                            self.clear(source);
                        }
                    }
                }
                Err(Stop::Item(trouble)) => {
                    self.carried
                        .result
                        .failed
                        .push(trouble.with(source.clone()));
                }
                Err(Stop::All(ended)) => return Err(ended),
            }
            self.cx.set_done(self.total.get(), None);
        }
        Ok(())
    }

    /// Both ends are the same other computer, so it does the work by itself.
    fn on_one(&mut self, ask: &Ask) -> Result<(), Ended> {
        let mut groups: Vec<(Resolution, Vec<&String>)> = Vec::new();
        for source in &self.job.sources {
            let answer = self.job.answers.get(source).copied();
            let answer = answer.unwrap_or(Resolution::KeepBoth);
            match groups.iter_mut().find(|(held, _)| *held == answer) {
                Some((_, group)) => group.push(source),
                None => groups.push((answer, vec![source])),
            }
        }
        for (answer, group) in groups {
            let moves = self.job.op == TransferOp::Move;
            let mut args = json!({
                "paths": group, "into": self.job.dir, "move": moves,
                "conflict": super::super::ops::Conflict::from(answer),
            });
            // It counts towards the limit, and each piece has to go out as one request.
            if let Some(agent) = &self.job.agent {
                args["agent"] = json!(agent);
            }
            let Some(pieces) = pieces("files.transfer", args) else {
                return Err(Ended::Failed(
                    "A name or path is too long to send to another computer.".to_owned(),
                ));
            };
            for piece in pieces {
                self.piece_on_one(ask, piece)?;
            }
        }
        Ok(())
    }

    fn piece_on_one(&mut self, ask: &Ask, args: Value) -> Result<(), Ended> {
        let sources: Vec<String> = args["paths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|path| path.as_str().map(str::to_owned))
            .collect();
        let moves = args["move"] == true;
        let all = |stop: Stop| match stop {
            Stop::All(ended) => ended,
            Stop::Item(trouble) => Ended::Failed(trouble.error),
        };
        self.stopped().map_err(all)?;
        // A job nobody knows the number of couldn't be stopped.
        let answer = match self.held(ask.call("files.transfer", args)).map_err(all)? {
            Ok(answer) => answer,
            Err(error) if error.of_item() => {
                let failed = sources.into_iter().map(|path| Failure {
                    path,
                    error: error.message.clone(),
                    code: Some(error.code.clone()).filter(|code| code != "failed"),
                });
                self.carried.result.failed.extend(failed);
                return Ok(());
            }
            Err(error) => return Err(Ended::Failed(error.message)),
        };
        let job = answer["job"].as_str().unwrap_or_default().to_owned();
        self.begun(0);
        let came = match self.follow(ask, &job) {
            Ok(came) => came,
            Err(Stop::Item(trouble)) => Came {
                created: Vec::new(),
                error: Some(trouble),
            },
            Err(Stop::All(ended)) => {
                let stop = ask.call("files.job_stop", json!({ "id": job }));
                let _ = wait(within(STOP_WAIT, stop));
                return Err(ended);
            }
        };
        let pairs = paired(&sources, &came.created);
        if let Some(trouble) = came.error {
            // That computer says what went wrong first, not with which of them.
            let missing = sources
                .iter()
                .filter(|source| !pairs.iter().any(|(from, _)| from == *source));
            self.carried
                .result
                .failed
                .extend(missing.map(|path| Failure {
                    path: path.clone(),
                    error: trouble.error.clone(),
                    code: trouble.code.clone(),
                }));
        }
        self.carried
            .done
            .extend(pairs.iter().map(|(from, _)| from.clone()));
        if moves {
            for (from, to) in pairs {
                self.change.moved.push(Moved {
                    device: ask.device.clone(),
                    from,
                    to,
                });
            }
        } else {
            self.made_there.extend(came.created.iter().cloned());
        }
        self.carried.result.created.extend(came.created);
        Ok(())
    }

    fn note(&mut self) {
        let Some(window) = &self.job.window else {
            return;
        };
        let mut change = std::mem::take(&mut self.change);
        if let Some(to) = self.to.as_ref().filter(|_| !self.made_there.is_empty()) {
            let paths = std::mem::take(&mut self.made_there);
            // Without this it isn't known later whether they changed, and Undo leaves them alone.
            let made = wait(within(STAMP_WAIT, made_there(to, paths)));
            change.made.extend(made.unwrap_or_default());
        }
        let label = match self.job.op {
            TransferOp::Copy => "Copy",
            TransferOp::Move => "Move",
        };
        keep(window, label, change);
    }
}

async fn stop_job(ask: Option<&Ask>, job: &str) {
    if let Some(ask) = ask.filter(|_| !job.is_empty()) {
        let _ = ask.call("files.job_stop", json!({ "id": job })).await;
    }
}

/// One item's own trouble leaves the others to be tried. A lost server or a stop doesn't.
fn one_or_all(ended: Ended) -> Stop {
    match ended {
        Ended::Failed(error) => Stop::item(error),
        ended => Stop::All(ended),
    }
}

/// Which copy belongs to which source: all in order when none is missing, and by name otherwise.
pub(super) fn paired(sources: &[String], created: &[String]) -> Vec<(String, String)> {
    if sources.len() == created.len() {
        return sources
            .iter()
            .cloned()
            .zip(created.iter().cloned())
            .collect();
    }
    sources
        .iter()
        .filter_map(|source| {
            let copy = created
                .iter()
                .find(|copy| name_of(copy) == name_of(source))?;
            Some((source.clone(), copy.clone()))
        })
        .collect()
}

fn own_device() -> Result<String, String> {
    crate::server_api::device()
        .map(|(id, _)| id)
        .or_else(|| cfg!(test).then(|| "dev_here".to_owned()))
        .ok_or_else(|| "Misty is still starting. Try again in a moment.".to_owned())
}

impl BetweenJob {
    fn work(&self, cx: &JobContext) -> Result<Value, JobError> {
        let _busy = Busy::begin();
        let server = self.server.clone().ok_or_else(|| JobError::failed(QUIT))?;
        let ask = |end: &Option<End>| {
            end.as_ref()
                .map(|end| Ask::agent(server.clone(), &end.device, self.agent.as_deref()))
        };
        let (from, to) = (ask(&self.from), ask(&self.to));
        let one = match (&from, &to) {
            (Some(from), Some(to)) if from.device == to.device => Some(from.clone()),
            (None, None) => return Err(JobError::failed("Both are on this computer.")),
            _ => None,
        };
        let mut run = Run {
            job: self,
            cx,
            server: server.clone(),
            from,
            to,
            carried: Carried::default(),
            change: Elsewhere::default(),
            made_there: Vec::new(),
            total: Cell::new(0),
            past: 0,
        };
        let ended = match &one {
            Some(ask) => run.on_one(ask),
            None => run.across(),
        };
        // Quitting ends the Undo lists too, and may not wait for another computer.
        if !matches!(ended, Err(Ended::Left)) {
            run.note();
        }
        ended.map_err(job_error)?;
        serde_json::to_value(run.carried).map_err(JobError::failed)
    }
}

impl Job for BetweenJob {
    const KIND: &'static str = "files.between";
    const RESUMABLE: bool = false;
    const MAX_RUNNING: usize = 4;

    fn label(&self) -> String {
        let what = match self.sources.as_slice() {
            [one] => format!("\u{201c}{}\u{201d}", name_of(one)),
            many => format!("{} items", many.len()),
        };
        let looks = self.window.is_none() && self.agent.is_none();
        let verb = match self.op {
            _ if looks => "Getting",
            TransferOp::Copy => "Copying",
            TransferOp::Move => "Moving",
        };
        match (&self.from, &self.to) {
            (Some(from), Some(to)) if from.device == to.device => {
                format!("{verb} {what} on {}", from.name)
            }
            (Some(from), Some(to)) => format!("{verb} {what} from {} to {}", from.name, to.name),
            (Some(from), None) => format!("{verb} {what} from {}", from.name),
            (None, Some(to)) => format!("{verb} {what} to {}", to.name),
            (None, None) => format!("{verb} {what}"),
        }
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move { tokio::task::block_in_place(|| self.work(cx)) })
    }
}

/// One end by its device id. This computer's own id means here.
pub(super) async fn end_of(server: &Server, device: Option<String>) -> Option<End> {
    let device =
        device.filter(|device| !device.is_empty() && own_device().as_ref() != Ok(device))?;
    let name = super::ask::name_of(server, &device).await;
    Some(End { device, name })
}

/// What in `dir` already has one of these names, asked before a copy starts.
async fn taken(
    from: Option<&Ask>,
    to: Option<&Ask>,
    sources: &[String],
    dir: &str,
) -> Result<Vec<Value>, AskError> {
    let same = from.map(|ask| &ask.device) == to.map(|ask| &ask.device);
    let Some(to) = to else {
        let (names, dir) = (sources.to_vec(), dir.to_owned());
        return crate::files::blocking(move || taken_here(&names, &dir))
            .await
            .map_err(|error| AskError::new("failed", error));
    };
    if same {
        // That computer knows whether an item is in that folder already, which is no conflict.
        let found = to
            .call("files.conflicts", json!({ "sources": sources, "dir": dir }))
            .await?;
        return Ok(found.as_array().cloned().unwrap_or_default());
    }
    let listing = to
        .call("files.list", json!({ "path": dir, "hidden": true }))
        .await?;
    let entries = listing["entries"].as_array().cloned().unwrap_or_default();
    let by_name: HashMap<String, &Value> = entries
        .iter()
        .filter_map(|entry| Some((entry["name"].as_str()?.to_lowercase(), entry)))
        .collect();
    let mut found = Vec::new();
    for source in sources {
        // Most disks take two spellings of the same letters for one name.
        if let Some(entry) = by_name.get(&name_of(source).to_lowercase()) {
            found.push(json!({ "source": source, "existing": entry }));
        }
    }
    Ok(found)
}

fn taken_here(sources: &[String], dir: &str) -> Result<Vec<Value>, String> {
    let dir = asked_path(dir)?;
    let folder =
        files_gate::dir(&dir, Access::Read).map_err(|error| failed(&dir, io_text(&error)))?;
    let mut found = Vec::new();
    for source in sources {
        let name = name_of(source);
        if files_gate::holds(&folder, OsStr::new(name)).unwrap_or(false) {
            if let Ok(existing) = files_entry_for(&folder.path().join(name)) {
                let conflict = Conflict {
                    source: source.clone(),
                    existing,
                };
                found.push(serde_json::to_value(conflict).map_err(|error| error.to_string())?);
            }
        }
    }
    Ok(found)
}

/// What stands in the way of a copy between two computers.
#[tauri::command]
pub async fn files_conflicts_on(
    webview: tauri::Webview,
    from: Option<String>,
    to: Option<String>,
    sources: Vec<String>,
    dir: String,
) -> Result<Vec<Value>, AskError> {
    person_window(&webview).map_err(|error| AskError::new("refused", error))?;
    let server = signed_in().map_err(|error| AskError::new("signed_out", error))?;
    let ask = |device: Option<String>| {
        device
            .filter(|device| own_device().as_ref() != Ok(device))
            .map(|device| Ask::person(server.clone(), &device))
    };
    taken(ask(from).as_ref(), ask(to).as_ref(), &sources, &dir).await
}

/// Copies or moves between two of the person's computers. None is this one.
#[tauri::command]
#[allow(clippy::too_many_arguments, reason = "each is named by the page")]
pub async fn files_transfer_on(
    webview: tauri::Webview,
    op: TransferOp,
    from: Option<String>,
    to: Option<String>,
    sources: Vec<String>,
    dir: String,
    resolutions: HashMap<String, Resolution>,
    op_id: String,
) -> Result<TransferResult, String> {
    person_window(&webview)?;
    let server = signed_in()?;
    let (from, to) = (end_of(&server, from).await, end_of(&server, to).await);
    if from.is_none() {
        asked_paths(&sources)?;
    }
    if to.is_none() {
        asked_path(&dir)?;
    }
    if from == to && inside_itself(&sources, &dir) {
        return Err("A folder can't go inside itself.".to_owned());
    }
    let job = BetweenJob {
        op,
        window: Some(webview.label().to_owned()),
        from,
        to,
        sources,
        dir,
        answers: resolutions,
        agent: None,
        server: Some(server),
    };
    run_transfer(&op_id, job).await
}

fn inside_itself(sources: &[String], dir: &str) -> bool {
    let mut at = Some(dir);
    while let Some(folder) = at {
        if sources.iter().any(|source| source == folder) {
            return true;
        }
        at = parent_of(folder);
    }
    false
}

/// Where a copy of `source` would go, for the checks made before it starts.
pub(super) fn landing(dir: &str, source: &str) -> String {
    joined(dir, name_of(source))
}

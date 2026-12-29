// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! The job manager. Jobs wait in one queue ordered by priority, then by when they were asked for,
//! and run as tasks on the async runtime, whose threads steal work from each other. At most `slots`
//! run at once; low-priority work (indexing, hashing) takes at most a quarter of them, and each kind
//! may cap how many of itself run together. When nothing is free and a more urgent job waits, the
//! lowest running job is asked to yield: it saves its state and goes back to the queue. Pausing a
//! job keeps it, state and all, until it is resumed; cancelling ends it. When Misty starts, jobs
//! left queued or running are queued again if their kind can resume, and marked failed otherwise.
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::Duration,
};

use tokio::{
    runtime::Handle,
    sync::{broadcast, oneshot},
};

use crate::jobs::{
    context::{Control, JobContext},
    decode, encode,
    store::{now_ms, JobRow, Store},
    Erased, Interrupt, Job, JobError, JobEvent, JobId, JobResult, Priority, Progress, Status,
};

type Resume = fn(&[u8]) -> JobResult<Box<dyn Erased>>;

fn resume_of<J: Job>(bytes: &[u8]) -> JobResult<Box<dyn Erased>> {
    Ok(Box::new(decode::<J>(bytes)?))
}

#[derive(Default)]
pub struct Kinds {
    resume: HashMap<&'static str, (Resume, bool)>,
}

impl Kinds {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add<J: Job>(&mut self) -> &mut Self {
        self.resume.insert(J::KIND, (resume_of::<J>, J::RESUMABLE));
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Completed(serde_json::Value),
    Failed(String),
    Cancelled,
}

struct Pending {
    id: JobId,
    job: Box<dyn Erased>,
    seq: u64,
    progress: Progress,
}

struct Running {
    kind: &'static str,
    label: String,
    priority: Priority,
    resumable: bool,
    control: Arc<Control>,
    yielding: bool,
}

#[derive(Default)]
struct Sched {
    queued: Vec<Pending>,
    paused: HashMap<JobId, Pending>,
    running: HashMap<JobId, Running>,
    waiters: HashMap<JobId, Vec<oneshot::Sender<Outcome>>>,
    seq: u64,
}

pub(crate) struct Inner {
    store: Mutex<Store>,
    kinds: Kinds,
    events: broadcast::Sender<JobEvent>,
    slots: usize,
    sched: Mutex<Sched>,
    runtime: Handle,
    closing: AtomicBool,
}

#[derive(Clone)]
pub struct Jobs {
    inner: Arc<Inner>,
}

const GRACE: Duration = Duration::from_secs(5);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn default_slots() -> usize {
    std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(4)
        .clamp(2, 8)
}

impl Jobs {
    pub fn open(path: &Path, kinds: Kinds, runtime: Handle) -> JobResult<Self> {
        Ok(Self::with(
            Store::open(path)?,
            kinds,
            runtime,
            default_slots(),
        ))
    }

    pub fn in_memory(kinds: Kinds, runtime: Handle, slots: usize) -> JobResult<Self> {
        Ok(Self::with(
            Store::in_memory()?,
            kinds,
            runtime,
            slots.max(1),
        ))
    }

    fn with(store: Store, kinds: Kinds, runtime: Handle, slots: usize) -> Self {
        let (events, _) = broadcast::channel(1024);
        Self {
            inner: Arc::new(Inner {
                store: Mutex::new(store),
                kinds,
                events,
                slots,
                sched: Mutex::new(Sched::default()),
                runtime,
                closing: AtomicBool::new(false),
            }),
        }
    }

    pub fn start(&self) -> JobResult<()> {
        let rows = {
            let store = lock(&self.inner.store);
            store.prune()?;
            store.unfinished()?
        };
        for row in rows {
            self.inner.reconcile(row);
        }
        self.inner.pump();
        Ok(())
    }

    pub fn subscribe(&self) -> broadcast::Receiver<JobEvent> {
        self.inner.events.subscribe()
    }

    pub fn dispatch<J: Job>(&self, job: J) -> JobResult<JobId> {
        self.dispatch_as(JobId::new(), job)
    }

    /// As `dispatch`, under an id the caller already knows, so it can recognise the job's first
    /// event. A job that is already there under the same key keeps its own id.
    pub fn dispatch_as<J: Job>(&self, id: JobId, job: J) -> JobResult<JobId> {
        if let Some(key) = job.dedup_key() {
            if let Some(live) = lock(&self.inner.store).live_with_key(J::KIND, &key)? {
                return Ok(live);
            }
        }
        let now = now_ms();
        let row = JobRow {
            id,
            kind: J::KIND.to_owned(),
            label: job.label(),
            status: Status::Queued,
            priority: job.priority(),
            dedup_key: job.dedup_key(),
            state: Some(encode(&job)?),
            progress: None,
            output: None,
            error: None,
            created_at: now,
            updated_at: now,
            finished_at: None,
        };
        lock(&self.inner.store).insert(&row)?;
        self.inner.enqueue(id, Box::new(job), Progress::default());
        self.inner.pump();
        Ok(id)
    }

    pub async fn run_now<T: Send + 'static>(
        &self,
        kind: &'static str,
        label: &str,
        priority: Priority,
        work: impl FnOnce(&JobContext) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (sender, receiver) = oneshot::channel::<Result<T, String>>();
        let passing = crate::jobs::Passing {
            kind,
            label: label.to_owned(),
            priority,
            work: Mutex::new(Some(Box::new(move |cx: &JobContext| {
                let result = work(cx);
                let failed = result.as_ref().err().cloned();
                let _ = sender.send(result);
                match failed {
                    Some(reason) => Err(JobError::Failed(reason)),
                    None => Ok(serde_json::Value::Null),
                }
            }))),
        };
        self.inner
            .enqueue(JobId::new(), Box::new(passing), Progress::default());
        self.inner.pump();
        receiver
            .await
            .unwrap_or_else(|_| Err("This work stopped before it finished.".to_owned()))
    }

    pub fn pause(&self, id: JobId) -> JobResult<()> {
        let mut sched = lock(&self.inner.sched);
        if let Some(running) = sched.running.get(&id) {
            running.control.ask(Interrupt::Pause);
            return Ok(());
        }
        let Some(index) = sched.queued.iter().position(|pending| pending.id == id) else {
            return Err(JobError::NotFound);
        };
        let pending = sched.queued.remove(index);
        let state = pending.job.state()?;
        let event = self.inner.event_for(&pending, Status::Paused);
        sched.paused.insert(id, pending);
        drop(sched);
        let store = lock(&self.inner.store);
        store.save_state(id, &state, &event.progress.clone().unwrap_or_default())?;
        store.set_status(id, Status::Paused)?;
        drop(store);
        self.inner.emit(event);
        Ok(())
    }

    pub fn resume(&self, id: JobId) -> JobResult<()> {
        let held = lock(&self.inner.sched).paused.remove(&id);
        let pending = match held {
            Some(pending) => pending,
            None => {
                let row = lock(&self.inner.store).get(id)?.ok_or(JobError::NotFound)?;
                if row.status != Status::Paused {
                    return Err(JobError::NotResumable);
                }
                let (resume, _) = self
                    .inner
                    .kinds
                    .resume
                    .get(row.kind.as_str())
                    .copied()
                    .ok_or(JobError::UnknownKind)?;
                let state = row.state.ok_or(JobError::NotResumable)?;
                let job = resume(&state)?;
                let seq = self.inner.next_seq();
                Pending {
                    id,
                    job,
                    seq,
                    progress: row.progress.unwrap_or_default(),
                }
            }
        };
        lock(&self.inner.store).set_status(id, Status::Queued)?;
        let event = self.inner.event_for(&pending, Status::Queued);
        lock(&self.inner.sched).queued.push(pending);
        self.inner.emit(event);
        self.inner.pump();
        Ok(())
    }

    pub fn cancel(&self, id: JobId) -> JobResult<()> {
        let mut sched = lock(&self.inner.sched);
        if let Some(running) = sched.running.get(&id) {
            running.control.ask(Interrupt::Cancel);
            return Ok(());
        }
        let pending = match sched.queued.iter().position(|pending| pending.id == id) {
            Some(index) => Some(sched.queued.remove(index)),
            None => sched.paused.remove(&id),
        };
        drop(sched);
        match pending {
            Some(mut pending) => {
                pending.job.abandon();
                lock(&self.inner.store).finish(
                    id,
                    Status::Cancelled,
                    None,
                    None,
                    &pending.progress,
                )?;
                let event = self.inner.event_for(&pending, Status::Cancelled);
                self.inner.emit(event);
                self.inner.settle(id, Outcome::Cancelled);
                Ok(())
            }
            None => {
                let row = lock(&self.inner.store).get(id)?.ok_or(JobError::NotFound)?;
                if row.status.finished() {
                    return Ok(());
                }
                lock(&self.inner.store).finish(
                    id,
                    Status::Cancelled,
                    None,
                    None,
                    &row.progress.clone().unwrap_or_default(),
                )?;
                self.inner.emit(JobEvent {
                    id,
                    kind: row.kind,
                    label: row.label,
                    status: Status::Cancelled,
                    progress: row.progress,
                    error: None,
                    output: None,
                });
                self.inner.settle(id, Outcome::Cancelled);
                Ok(())
            }
        }
    }

    pub fn get(&self, id: JobId) -> JobResult<Option<JobRow>> {
        lock(&self.inner.store).get(id)
    }

    pub fn list(&self, limit: usize) -> JobResult<Vec<JobRow>> {
        lock(&self.inner.store).list(limit)
    }

    pub fn clear_finished(&self) -> JobResult<()> {
        lock(&self.inner.store).clear_finished()
    }

    pub async fn wait(&self, id: JobId) -> Outcome {
        let receiver = {
            let mut sched = lock(&self.inner.sched);
            let live = sched.running.contains_key(&id)
                || sched.paused.contains_key(&id)
                || sched.queued.iter().any(|pending| pending.id == id);
            if live {
                let (sender, receiver) = oneshot::channel();
                sched.waiters.entry(id).or_default().push(sender);
                Some(receiver)
            } else {
                None
            }
        };
        match receiver {
            Some(receiver) => receiver
                .await
                .unwrap_or_else(|_| Outcome::Failed("Misty stopped before this finished.".into())),
            None => self.outcome_of(id),
        }
    }

    fn outcome_of(&self, id: JobId) -> Outcome {
        match lock(&self.inner.store).get(id) {
            Ok(Some(row)) => match row.status {
                Status::Completed => Outcome::Completed(row.output.unwrap_or_default()),
                Status::Cancelled => Outcome::Cancelled,
                _ => Outcome::Failed(
                    row.error
                        .unwrap_or_else(|| "This job didn't finish.".to_owned()),
                ),
            },
            Ok(None) => Outcome::Completed(serde_json::Value::Null),
            Err(error) => Outcome::Failed(error.to_string()),
        }
    }

    pub async fn shutdown(&self) {
        self.inner.closing.store(true, Ordering::SeqCst);
        let resumable: Vec<Arc<Control>> = lock(&self.inner.sched)
            .running
            .values()
            .filter(|running| running.resumable)
            .map(|running| running.control.clone())
            .collect();
        for control in &resumable {
            control.ask(Interrupt::Yield);
        }
        let deadline = tokio::time::Instant::now() + GRACE;
        let mut events = self.subscribe();
        while tokio::time::Instant::now() < deadline {
            let waiting = lock(&self.inner.sched)
                .running
                .values()
                .any(|running| running.resumable);
            if !waiting {
                return;
            }
            let _ = tokio::time::timeout_at(deadline, events.recv()).await;
        }
    }
}

impl Inner {
    fn next_seq(&self) -> u64 {
        let mut sched = lock(&self.sched);
        sched.seq += 1;
        sched.seq
    }

    fn enqueue(&self, id: JobId, job: Box<dyn Erased>, progress: Progress) {
        let seq = self.next_seq();
        let pending = Pending {
            id,
            job,
            seq,
            progress,
        };
        let event = self.event_for(&pending, Status::Queued);
        lock(&self.sched).queued.push(pending);
        self.emit(event);
    }

    fn reconcile(&self, row: JobRow) {
        let known = self.kinds.resume.get(row.kind.as_str()).copied();
        let restored = match (known, &row.state) {
            (Some((resume, resumable)), Some(state))
                if resumable || row.status == Status::Queued =>
            {
                resume(state).ok()
            }
            _ => None,
        };
        let store = lock(&self.store);
        match restored {
            Some(job) if row.status == Status::Paused => {
                drop(store);
                let seq = self.next_seq();
                lock(&self.sched).paused.insert(
                    row.id,
                    Pending {
                        id: row.id,
                        job,
                        seq,
                        progress: row.progress.unwrap_or_default(),
                    },
                );
            }
            Some(job) => {
                let _ = store.set_status(row.id, Status::Queued);
                drop(store);
                self.enqueue(row.id, job, row.progress.unwrap_or_default());
            }
            None => {
                let reason = "Misty quit before this finished.";
                let _ = store.fail(row.id, reason);
                drop(store);
                self.emit(JobEvent {
                    id: row.id,
                    kind: row.kind,
                    label: row.label,
                    status: Status::Failed,
                    progress: row.progress,
                    error: Some(reason.to_owned()),
                    output: None,
                });
            }
        }
    }

    fn event_for(&self, pending: &Pending, status: Status) -> JobEvent {
        JobEvent {
            id: pending.id,
            kind: pending.job.kind().to_owned(),
            label: pending.job.label(),
            status,
            progress: Some(pending.progress.clone()),
            error: None,
            output: None,
        }
    }

    pub(crate) fn emit(&self, event: JobEvent) {
        let _ = self.events.send(event);
    }

    pub(crate) fn progressed(&self, id: JobId, progress: Progress) {
        let known = lock(&self.sched)
            .running
            .get(&id)
            .map(|running| (running.kind, running.label.clone()));
        if let Some((kind, label)) = known {
            self.emit(JobEvent {
                id,
                kind: kind.to_owned(),
                label,
                status: Status::Running,
                progress: Some(progress),
                error: None,
                output: None,
            });
        }
    }

    pub(crate) fn save_state(&self, id: JobId, state: &[u8], progress: &Progress) -> JobResult<()> {
        lock(&self.store).save_state(id, state, progress)
    }

    fn settle(&self, id: JobId, outcome: Outcome) {
        let waiters = lock(&self.sched).waiters.remove(&id).unwrap_or_default();
        for waiter in waiters {
            let _ = waiter.send(outcome.clone());
        }
    }

    fn fits(sched: &Sched, slots: usize, pending: &Pending) -> bool {
        if sched.running.len() >= slots {
            return false;
        }
        let kind = pending.job.kind();
        let same_kind = sched
            .running
            .values()
            .filter(|running| running.kind == kind)
            .count();
        if same_kind >= pending.job.max_running() {
            return false;
        }
        if pending.job.priority() == Priority::Low {
            let low = sched
                .running
                .values()
                .filter(|running| running.priority == Priority::Low)
                .count();
            return low < (slots / 4).max(1);
        }
        true
    }

    fn pump(self: &Arc<Self>) {
        if self.closing.load(Ordering::SeqCst) {
            return;
        }
        loop {
            let mut sched = lock(&self.sched);
            sched.queued.sort_by(|a, b| {
                b.job
                    .priority()
                    .cmp(&a.job.priority())
                    .then(a.seq.cmp(&b.seq))
            });
            let next = sched
                .queued
                .iter()
                .position(|pending| Self::fits(&sched, self.slots, pending));
            let Some(index) = next else {
                self.make_room(&mut sched);
                return;
            };
            let pending = sched.queued.remove(index);
            let control = Arc::new(Control::default());
            sched.running.insert(
                pending.id,
                Running {
                    kind: pending.job.kind(),
                    label: pending.job.label(),
                    priority: pending.job.priority(),
                    resumable: pending.job.resumable(),
                    control: control.clone(),
                    yielding: false,
                },
            );
            drop(sched);
            let inner = self.clone();
            self.runtime
                .spawn(async move { inner.run(pending, control).await });
        }
    }

    fn make_room(&self, sched: &mut Sched) {
        let Some(urgent) = sched.queued.first().map(|pending| pending.job.priority()) else {
            return;
        };
        if sched.running.len() < self.slots {
            return;
        }
        let lowest = sched
            .running
            .iter_mut()
            .filter(|(_, running)| {
                running.resumable && !running.yielding && running.priority < urgent
            })
            .min_by_key(|(_, running)| running.priority);
        if let Some((_, running)) = lowest {
            running.yielding = true;
            running.control.ask(Interrupt::Yield);
        }
    }

    async fn run(self: Arc<Self>, pending: Pending, control: Arc<Control>) {
        let id = pending.id;
        let _ = lock(&self.store).set_status(id, Status::Running);
        self.emit(self.event_for(&pending, Status::Running));
        let Pending {
            job, seq, progress, ..
        } = pending;
        let cx = JobContext::new(id, self.clone(), control);
        cx.restore_progress(progress);
        let task = self.runtime.spawn(async move {
            let mut job = job;
            let result = job.run(&cx).await;
            let progress = cx.progress();
            (job, result, progress)
        });
        let finished = task.await;
        match finished {
            Ok((job, result, progress)) => self.finished(id, job, seq, result, progress),
            Err(_) => {
                let reason = "Something went wrong while this ran.";
                let _ = lock(&self.store).fail(id, reason);
                let (kind, label) = self
                    .left_running(id)
                    .map(|running| (running.kind.to_owned(), running.label))
                    .unwrap_or_default();
                self.emit(JobEvent {
                    id,
                    kind,
                    label,
                    status: Status::Failed,
                    progress: None,
                    error: Some(reason.to_owned()),
                    output: None,
                });
                self.settle(id, Outcome::Failed(reason.to_owned()));
            }
        }
        self.pump();
    }

    /// Only after how it ended is saved: until then, whoever waits for the job must see it running,
    /// or they would read a row that doesn't say how it ended yet.
    fn left_running(&self, id: JobId) -> Option<Running> {
        lock(&self.sched).running.remove(&id)
    }

    fn finished(
        &self,
        id: JobId,
        job: Box<dyn Erased>,
        seq: u64,
        result: JobResult,
        progress: Progress,
    ) {
        let mut pending = Pending {
            id,
            job,
            seq,
            progress,
        };
        match result {
            Ok(output) => {
                let store = lock(&self.store);
                if pending.job.keep_record() {
                    let _ = store.finish(
                        id,
                        Status::Completed,
                        Some(&output),
                        None,
                        &pending.progress,
                    );
                } else {
                    let _ = store.remove(id);
                }
                drop(store);
                self.left_running(id);
                let mut event = self.event_for(&pending, Status::Completed);
                event.output = Some(output.clone());
                self.emit(event);
                self.settle(id, Outcome::Completed(output));
            }
            Err(JobError::Interrupted(Interrupt::Cancel)) => {
                let _ =
                    lock(&self.store).finish(id, Status::Cancelled, None, None, &pending.progress);
                self.left_running(id);
                self.emit(self.event_for(&pending, Status::Cancelled));
                self.settle(id, Outcome::Cancelled);
            }
            Err(JobError::Interrupted(interrupt)) => {
                let status = match interrupt {
                    Interrupt::Pause => Status::Paused,
                    _ => Status::Queued,
                };
                match pending.job.state() {
                    Ok(state) => {
                        let store = lock(&self.store);
                        let _ = store.save_state(id, &state, &pending.progress);
                        let _ = store.set_status(id, status);
                    }
                    Err(error) => {
                        let _ = lock(&self.store).fail(id, &error.to_string());
                    }
                }
                let event = self.event_for(&pending, status);
                let mut sched = lock(&self.sched);
                let cancelled = sched
                    .running
                    .remove(&id)
                    .is_some_and(|running| running.control.asked() == Some(Interrupt::Cancel));
                if cancelled {
                    // The cancel came after the job had already stopped to pause.
                    drop(sched);
                    pending.job.abandon();
                    let _ = lock(&self.store).finish(
                        id,
                        Status::Cancelled,
                        None,
                        None,
                        &pending.progress,
                    );
                    self.emit(self.event_for(&pending, Status::Cancelled));
                    self.settle(id, Outcome::Cancelled);
                    return;
                }
                if status == Status::Paused {
                    sched.paused.insert(id, pending);
                } else {
                    sched.queued.push(pending);
                }
                drop(sched);
                self.emit(event);
            }
            Err(error) => {
                let reason = error.to_string();
                let _ = lock(&self.store).fail(id, &reason);
                self.left_running(id);
                let mut event = self.event_for(&pending, Status::Failed);
                event.error = Some(reason.clone());
                self.emit(event);
                self.settle(id, Outcome::Failed(reason));
            }
        }
    }
}

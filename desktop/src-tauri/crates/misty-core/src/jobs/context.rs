// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! What a running job holds: its id, a way to say how far it has got, a way to save its state so a
//! restart picks up from there, and the one place it learns it should stop. A job checks
//! `interrupted` at its safe points (between files, between chunks); the check costs one atomic
//! load, so a tight loop may call it every step.
use std::{
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::jobs::{manager::Inner, Interrupt, JobError, JobId, JobResult, Progress, Unit};

const RUN: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;
const YIELD: u8 = 3;

const PROGRESS_EVERY: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(crate) struct Control(AtomicU8);

impl Control {
    pub(crate) fn ask(&self, interrupt: Interrupt) {
        let value = match interrupt {
            Interrupt::Pause => PAUSE,
            Interrupt::Cancel => CANCEL,
            Interrupt::Yield => YIELD,
        };
        let _ = self
            .0
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |current| {
                (current != CANCEL).then_some(value)
            });
    }

    pub(crate) fn asked(&self) -> Option<Interrupt> {
        match self.0.load(Ordering::SeqCst) {
            RUN => None,
            PAUSE => Some(Interrupt::Pause),
            CANCEL => Some(Interrupt::Cancel),
            _ => Some(Interrupt::Yield),
        }
    }
}

struct Reported {
    progress: Progress,
    sent: Option<Instant>,
}

pub struct JobContext {
    pub(crate) id: JobId,
    pub(crate) inner: Arc<Inner>,
    pub(crate) control: Arc<Control>,
    reported: Mutex<Reported>,
}

impl JobContext {
    pub(crate) fn new(id: JobId, inner: Arc<Inner>, control: Arc<Control>) -> Self {
        Self {
            id,
            inner,
            control,
            reported: Mutex::new(Reported {
                progress: Progress::default(),
                sent: None,
            }),
        }
    }

    pub fn id(&self) -> JobId {
        self.id
    }

    pub fn interrupted(&self) -> Option<Interrupt> {
        self.control.asked()
    }

    pub fn check(&self) -> JobResult<()> {
        match self.interrupted() {
            None => Ok(()),
            Some(interrupt) => Err(JobError::Interrupted(interrupt)),
        }
    }

    pub fn cancelled(&self) -> bool {
        self.interrupted().is_some()
    }

    pub fn set_total(&self, total: u64, unit: Unit) {
        let mut reported = self.lock();
        reported.progress.total = total;
        reported.progress.unit = unit;
        self.send(&mut reported, true);
    }

    pub fn advance(&self, by: u64, item: Option<&str>) {
        let mut reported = self.lock();
        reported.progress.done = reported.progress.done.saturating_add(by);
        if let Some(item) = item {
            reported.progress.item = Some(item.to_owned());
        }
        self.send(&mut reported, false);
    }

    pub fn set_done(&self, done: u64, item: Option<&str>) {
        let mut reported = self.lock();
        reported.progress.done = done;
        if let Some(item) = item {
            reported.progress.item = Some(item.to_owned());
        }
        self.send(&mut reported, false);
    }

    pub fn progress(&self) -> Progress {
        self.lock().progress.clone()
    }

    pub fn checkpoint<T: Serialize + ?Sized>(&self, state: &T) -> JobResult<()> {
        let bytes = crate::jobs::encode(state)?;
        let progress = self.progress();
        self.inner.save_state(self.id, &bytes, &progress)
    }

    pub(crate) fn restore_progress(&self, progress: Progress) {
        self.lock().progress = progress;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Reported> {
        self.reported
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn send(&self, reported: &mut Reported, now: bool) {
        let due = reported
            .sent
            .map(|sent| sent.elapsed() >= PROGRESS_EVERY)
            .unwrap_or(true);
        if now || due {
            reported.sent = Some(Instant::now());
            self.inner.progressed(self.id, reported.progress.clone());
        }
    }
}

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, LazyLock, Mutex,
    },
    time::Duration,
};

use super::{rescans, Burst, Event};

const BOUND: usize = 256;

struct Inbox {
    sender: mpsc::SyncSender<Burst>,
    lagged: AtomicBool,
}

impl Inbox {
    fn offer(&self, burst: Burst) -> bool {
        match self.sender.try_send(burst) {
            Ok(()) => true,
            Err(mpsc::TrySendError::Full(_)) => {
                self.lagged.store(true, Ordering::SeqCst);
                true
            }
            Err(mpsc::TrySendError::Disconnected(_)) => false,
        }
    }
}

static INBOXES: LazyLock<Mutex<Vec<Arc<Inbox>>>> = LazyLock::new(Mutex::default);

pub(crate) struct Subscription {
    receiver: mpsc::Receiver<Burst>,
    inbox: Arc<Inbox>,
}

#[derive(Clone)]
pub(crate) struct Feeder(Arc<Inbox>);

pub(crate) fn subscribe() -> Subscription {
    subscribe_with(BOUND)
}

fn subscribe_with(bound: usize) -> Subscription {
    let (sender, receiver) = mpsc::sync_channel(bound.max(1));
    let inbox = Arc::new(Inbox {
        sender,
        lagged: AtomicBool::new(false),
    });
    INBOXES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(inbox.clone());
    Subscription { receiver, inbox }
}

pub(super) fn broadcast(burst: Burst) {
    INBOXES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .retain(|inbox| inbox.offer(burst.clone()));
}

impl Subscription {
    pub(crate) fn recv(&self) -> Option<Burst> {
        self.receiver.recv().ok().map(|burst| self.caught_up(burst))
    }

    pub(crate) fn recv_timeout(&self, wait: Duration) -> Result<Burst, mpsc::RecvTimeoutError> {
        self.receiver
            .recv_timeout(wait)
            .map(|burst| self.caught_up(burst))
    }

    pub(crate) fn feeder(&self) -> Feeder {
        Feeder(self.inbox.clone())
    }

    fn caught_up(&self, mut burst: Burst) -> Burst {
        if self.inbox.lagged.swap(false, Ordering::SeqCst) {
            burst.events.extend(rescans(burst.through));
        }
        burst
    }
}

impl Feeder {
    pub(crate) fn feed(&self, events: Vec<Event>) {
        if !events.is_empty() {
            self.0.offer(Burst { events, through: 0 });
        }
    }
}

#[cfg(test)]
pub(super) fn subscribe_bounded(bound: usize) -> Subscription {
    subscribe_with(bound)
}

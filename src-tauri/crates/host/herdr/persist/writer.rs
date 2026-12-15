// Adapted from Herdr's crash-safe persistence design (https://github.com/herdrdev/herdr),
// licensed under the Apache License, Version 2.0. Changed by Misty: coalesces and debounces
// per-terminal JSON snapshot writes on a dedicated background thread using Misty's atomic IO. See NOTICE.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;
use tracing::warn;

const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(500);
const MAX_WAIT: Duration = Duration::from_secs(3);

struct PendingEntry {
    payload: serde_json::Value,
    first_queued: Instant,
    last_queued: Instant,
}

#[derive(Default)]
struct State {
    pending: HashMap<PathBuf, PendingEntry>,
    flush_requested: bool,
    shutdown: bool,
}

/// Debounced, coalescing, crash-safe snapshot writer.
///
/// Rapid updates for the same path overwrite the pending payload so only the
/// latest state hits disk, while guaranteeing writes flush within `max_wait`
/// even under continuous output.
pub(crate) struct PersistenceWriter {
    inner: Arc<(Mutex<State>, Condvar)>,
    debounce: Duration,
    max_wait: Duration,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl PersistenceWriter {
    pub(crate) fn new() -> Self {
        Self::with_timings(DEFAULT_DEBOUNCE, MAX_WAIT)
    }

    pub(crate) fn with_timings(debounce: Duration, max_wait: Duration) -> Self {
        let inner = Arc::new((Mutex::new(State::default()), Condvar::new()));
        Self {
            inner,
            debounce,
            max_wait,
            thread: Mutex::new(None),
        }
    }

    fn ensure_worker(&self) {
        let mut slot = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_some() {
            return;
        }
        let worker_inner = self.inner.clone();
        let debounce = self.debounce;
        let max_wait = self.max_wait;
        *slot = crate::herdr::thread_spawn::spawn_named("misty-host-persist", move || {
            run_worker(worker_inner, debounce, max_wait);
        })
        .ok();
    }

    /// Queue a serializable snapshot for crash-safe atomic persistence.
    pub(crate) fn schedule<T: Serialize>(&self, path: PathBuf, snapshot: &T) {
        self.ensure_worker();
        let Ok(payload) = serde_json::to_value(snapshot) else {
            return;
        };
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        state
            .pending
            .entry(path)
            .and_modify(|entry| {
                entry.payload = payload.clone();
                entry.last_queued = now;
            })
            .or_insert(PendingEntry {
                payload,
                first_queued: now,
                last_queued: now,
            });
        cvar.notify_one();
    }

    /// Persist a snapshot immediately (coalescing any pending write for that path).
    pub(crate) fn save_now<T: Serialize>(&self, path: PathBuf, snapshot: &T) {
        {
            let (lock, _) = &*self.inner;
            let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
            state.pending.remove(&path);
        }
        if let Err(error) = crate::herdr::persist::io::save_json_to_path(&path, snapshot) {
            warn!(path = %path.display(), %error, "couldn't persist snapshot");
        }
    }

    /// Trigger an immediate flush of all queued snapshots without waiting for debounce.
    #[allow(dead_code)]
    pub(crate) fn flush(&self) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.pending.is_empty() {
            state.flush_requested = true;
            cvar.notify_one();
        }
    }
}

impl Drop for PersistenceWriter {
    fn drop(&mut self) {
        {
            let (lock, cvar) = &*self.inner;
            let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
            state.shutdown = true;
            state.flush_requested = true;
            cvar.notify_all();
        }
        if let Some(handle) = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = handle.join();
        }
    }
}

fn run_worker(inner: Arc<(Mutex<State>, Condvar)>, debounce: Duration, max_wait: Duration) {
    let (lock, cvar) = &*inner;
    loop {
        let due: Vec<(PathBuf, serde_json::Value)> = {
            let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if state.pending.is_empty() {
                    if state.shutdown {
                        return;
                    }
                    state = cvar
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                    continue;
                }
                let now = Instant::now();
                let flush_all = state.shutdown || state.flush_requested;
                let mut next_wake: Option<Duration> = None;
                let mut ready_keys = Vec::new();
                for (path, entry) in &state.pending {
                    let quiet_deadline = entry.last_queued + debounce;
                    let hard_deadline = entry.first_queued + max_wait;
                    let deadline = quiet_deadline.min(hard_deadline);
                    if flush_all || now >= deadline {
                        ready_keys.push(path.clone());
                    } else {
                        let wait = deadline.saturating_duration_since(now);
                        next_wake = Some(match next_wake {
                            Some(current) => current.min(wait),
                            None => wait,
                        });
                    }
                }
                if !ready_keys.is_empty() {
                    if flush_all {
                        state.flush_requested = false;
                    }
                    break ready_keys
                        .into_iter()
                        .filter_map(|k| state.pending.remove(&k).map(|e| (k, e.payload)))
                        .collect();
                }
                if let Some(wait) = next_wake {
                    let (guard, _) = cvar
                        .wait_timeout(state, wait)
                        .unwrap_or_else(PoisonError::into_inner);
                    state = guard;
                }
            }
        };

        for (path, payload) in due {
            if let Err(error) = crate::herdr::persist::io::save_json_to_path(&path, &payload) {
                warn!(path = %path.display(), %error, "couldn't persist snapshot");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    struct Dummy {
        seq: u64,
        text: String,
    }

    #[test]
    fn coalesces_rapid_updates_and_flushes_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("term.json");
        {
            let writer = PersistenceWriter::with_timings(
                Duration::from_millis(80),
                Duration::from_millis(300),
            );
            for seq in 1..=20 {
                writer.schedule(
                    path.clone(),
                    &Dummy {
                        seq,
                        text: format!("line-{seq}"),
                    },
                );
            }
        }
        let loaded: Dummy = crate::herdr::persist::io::load_json(&path).unwrap();
        assert_eq!(loaded.seq, 20);
        assert_eq!(loaded.text, "line-20");
    }

    #[test]
    fn writes_after_debounce_without_needing_close() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("periodic.json");
        let writer = PersistenceWriter::with_timings(
            Duration::from_millis(30),
            Duration::from_millis(120),
        );
        writer.schedule(
            path.clone(),
            &Dummy {
                seq: 7,
                text: "crash-safe".into(),
            },
        );
        std::thread::sleep(Duration::from_millis(120));
        let loaded: Dummy = crate::herdr::persist::io::load_json(&path).unwrap();
        assert_eq!(loaded.seq, 7);
        assert_eq!(loaded.text, "crash-safe");
    }
}

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;

use misty_core::protocol::{HostEvent, HostFrame};

pub(crate) const OUTBOX_LIMIT: usize = 8 * 1024 * 1024;

enum Item {
    Frame(Vec<u8>),
    Flushed(mpsc::SyncSender<()>),
}

pub(crate) struct Outbox {
    frames: Option<mpsc::Sender<Item>>,
    queued: Arc<AtomicUsize>,
    lagging: Arc<AtomicBool>,
    writer: Option<JoinHandle<()>>,
    limit: usize,
}

impl Outbox {
    pub(crate) fn start<W: Write + Send + 'static>(
        writer: W,
        limit: usize,
    ) -> std::io::Result<Self> {
        let (frames, pending) = mpsc::channel::<Item>();
        let queued = Arc::new(AtomicUsize::new(0));
        let drained = queued.clone();
        let writer = crate::host::terminal::thread_spawn::spawn_named(
            "misty-host-client-writer",
            move || {
                let mut writer = writer;
                for item in pending {
                    let frame = match item {
                        Item::Frame(frame) => frame,
                        Item::Flushed(done) => {
                            let _ = done.send(());
                            continue;
                        }
                    };
                    let len = frame.len();
                    let written = writer.write_all(&frame).and_then(|()| writer.flush());
                    drained.fetch_sub(len, Ordering::AcqRel);
                    if written.is_err() {
                        break;
                    }
                }
            },
        )?;
        Ok(Self {
            frames: Some(frames),
            queued,
            lagging: Arc::new(AtomicBool::new(false)),
            writer: Some(writer),
            limit,
        })
    }

    pub(crate) fn reply(&self, frame: &HostFrame) {
        if let Ok(bytes) = misty_core::protocol::wire::encode_frame(frame) {
            self.push(bytes);
        }
    }

    pub(crate) fn event(&self, event: HostEvent) -> bool {
        let Ok(bytes) = misty_core::protocol::wire::encode_frame(&HostFrame::Event(event)) else {
            return false;
        };
        let queued = self.queued.load(Ordering::Acquire);
        if self.lagging.load(Ordering::Acquire) && queued <= self.limit / 2 {
            self.lagging.store(false, Ordering::Release);
        }
        if queued + bytes.len() > self.limit {
            if !self.lagging.swap(true, Ordering::AcqRel) {
                self.reply(&HostFrame::Event(HostEvent::Lagged));
            }
            return false;
        }
        self.push(bytes);
        true
    }

    #[cfg(test)]
    pub(crate) fn is_lagging(&self) -> bool {
        self.lagging.load(Ordering::Acquire)
    }

    pub(crate) fn queued(&self) -> usize {
        self.queued.load(Ordering::Acquire)
    }

    fn push(&self, bytes: Vec<u8>) {
        let Some(frames) = &self.frames else {
            return;
        };
        let len = bytes.len();
        self.queued.fetch_add(len, Ordering::AcqRel);
        if frames.send(Item::Frame(bytes)).is_err() {
            self.queued.fetch_sub(len, Ordering::AcqRel);
        }
    }

    pub(crate) fn flush(&self, timeout: std::time::Duration) -> bool {
        let Some(frames) = &self.frames else {
            return true;
        };
        let (done, flushed) = mpsc::sync_channel(1);
        if frames.send(Item::Flushed(done)).is_err() {
            return false;
        }
        flushed.recv_timeout(timeout).is_ok()
    }

    pub(crate) fn close(mut self) {
        self.frames.take();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

impl Drop for Outbox {
    fn drop(&mut self) {
        self.frames.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Condvar, Mutex};

    type Opened = (Mutex<(bool, Vec<u8>)>, Condvar);

    #[derive(Clone, Default)]
    struct Gate(Arc<Opened>);

    impl Write for Gate {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let (lock, opened) = &*self.0;
            let mut state = opened
                .wait_while(lock.lock().unwrap(), |state| !state.0)
                .unwrap();
            state.1.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn output(bytes: usize) -> HostEvent {
        HostEvent::TerminalOutput {
            id: "t".into(),
            seq: 1,
            bytes: vec![b'x'; bytes],
        }
    }

    #[test]
    fn a_slow_client_drops_live_output_past_its_limit_but_keeps_replies() {
        let gate = Gate::default();
        let outbox = Outbox::start(gate.clone(), 4096).unwrap();
        assert!(outbox.event(output(3000)));
        assert!(!outbox.event(output(3000)));
        assert!(outbox.is_lagging());
        outbox.reply(&HostFrame::Reply {
            req: 1,
            result: Ok(misty_core::protocol::Reply::Pong),
        });
        {
            let (lock, opened) = &*gate.0;
            lock.lock().unwrap().0 = true;
            opened.notify_all();
        }
        outbox.close();
        let written = gate.0 .0.lock().unwrap().1.clone();
        let mut reader = written.as_slice();
        let first: HostFrame = misty_core::protocol::wire::read_message(
            &mut reader,
            misty_core::protocol::wire::MAX_FRAME,
        )
        .unwrap();
        assert!(matches!(
            first,
            HostFrame::Event(HostEvent::TerminalOutput { .. })
        ));
        let second: HostFrame = misty_core::protocol::wire::read_message(
            &mut reader,
            misty_core::protocol::wire::MAX_FRAME,
        )
        .unwrap();
        assert_eq!(second, HostFrame::Event(HostEvent::Lagged));
        let third: HostFrame = misty_core::protocol::wire::read_message(
            &mut reader,
            misty_core::protocol::wire::MAX_FRAME,
        )
        .unwrap();
        assert!(matches!(third, HostFrame::Reply { req: 1, .. }));
        assert!(reader.is_empty());
    }

    #[test]
    fn a_client_that_caught_up_is_told_once_per_lag_and_gets_live_output_again() {
        let sink = Arc::new(Mutex::new(Vec::new()));
        struct Shared(Arc<Mutex<Vec<u8>>>);
        impl Write for Shared {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let outbox = Outbox::start(Shared(sink.clone()), 4096).unwrap();
        outbox.lagging.store(true, Ordering::Release);
        assert!(outbox.event(output(100)));
        assert!(!outbox.is_lagging());
        assert!(outbox.flush(std::time::Duration::from_secs(5)));
        outbox.close();
        let written = sink.lock().unwrap().clone();
        let mut reader = written.as_slice();
        let only: HostFrame = misty_core::protocol::wire::read_message(
            &mut reader,
            misty_core::protocol::wire::MAX_FRAME,
        )
        .unwrap();
        assert!(matches!(
            only,
            HostFrame::Event(HostEvent::TerminalOutput { .. })
        ));
        assert!(reader.is_empty());
    }
}

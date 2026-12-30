//! An open Misty window for tests. It answers what the background program asks the app, over the same frames.

use std::io::{self, Write};
use std::sync::{Arc, Mutex, Weak};

use misty_core::protocol::agent_runs::{self, AppAsk};
use misty_core::protocol::{wire, HostEvent, HostFrame};

use crate::host::clients::Client;
use crate::host::remote::peer::PeerClass;
use crate::host::remote::remote_control::RemoteControl;
use crate::host::runs::outbox::{Outbox, OUTBOX_LIMIT};

type Answer = dyn Fn(&AppAsk) -> Result<String, String> + Send + Sync;

#[derive(Default)]
struct Seen {
    bytes: Vec<u8>,
    asks: Vec<AppAsk>,
}

#[derive(Clone)]
struct Frames {
    seen: Arc<Mutex<Seen>>,
    remote: Weak<RemoteControl>,
    answer: Arc<Answer>,
}

impl Write for Frames {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.seen.lock().unwrap().bytes.extend_from_slice(bytes);
        while let Some(frame) = self.next_frame() {
            let HostFrame::Event(HostEvent::AppCall { id, ask }) = frame else {
                continue;
            };
            let ask: AppAsk = agent_runs::read(&ask).unwrap();
            self.seen.lock().unwrap().asks.push(ask.clone());
            if let Some(remote) = self.remote.upgrade() {
                remote.app_calls.answer(&id, (self.answer)(&ask));
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Frames {
    fn next_frame(&self) -> Option<HostFrame> {
        let mut seen = self.seen.lock().unwrap();
        let mut rest: &[u8] = &seen.bytes;
        let frame = wire::read_message(&mut rest, wire::MAX_FRAME).ok()?;
        let read = seen.bytes.len() - rest.len();
        seen.bytes.drain(..read);
        Some(frame)
    }
}

pub(crate) struct StandInApp {
    seen: Arc<Mutex<Seen>>,
}

impl StandInApp {
    /// Opens a window whose app answers every request with `answer`.
    pub(crate) fn open(
        remote: &Arc<RemoteControl>,
        client: u64,
        answer: impl Fn(&AppAsk) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let frames = Frames {
            seen: Arc::clone(&seen),
            remote: Arc::downgrade(remote),
            answer: Arc::new(answer),
        };
        remote.clients.insert(
            client,
            Arc::new(Client {
                outbox: Outbox::start(frames, OUTBOX_LIMIT).unwrap(),
                class: PeerClass::App,
            }),
        );
        Self { seen }
    }

    pub(crate) fn asks(&self) -> Vec<AppAsk> {
        self.seen.lock().unwrap().asks.clone()
    }
}

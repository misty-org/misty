use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use protocol::{HostError, HostEvent, HostFrame, Reply};

use crate::outbox::Outbox;
use crate::peer::PeerClass;

pub(crate) struct Client {
    pub outbox: Outbox,
    pub class: PeerClass,
}

#[derive(Default)]
pub(crate) struct Clients {
    map: Mutex<HashMap<u64, Arc<Client>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn is_live(event: &HostEvent) -> bool {
    matches!(
        event,
        HostEvent::TerminalOutput { .. } | HostEvent::ProcessOutput { .. }
    )
}

impl Clients {
    pub(crate) fn insert(&self, id: u64, client: Arc<Client>) {
        lock(&self.map).insert(id, client);
    }

    pub(crate) fn remove(&self, id: u64) -> Option<Arc<Client>> {
        lock(&self.map).remove(&id)
    }

    pub(crate) fn drain(&self) -> Vec<Arc<Client>> {
        lock(&self.map).drain().map(|(_, client)| client).collect()
    }

    pub(crate) fn len(&self) -> usize {
        lock(&self.map).len()
    }

    pub(crate) fn apps(&self) -> usize {
        lock(&self.map)
            .values()
            .filter(|client| client.class == PeerClass::App)
            .count()
    }

    fn get(&self, id: u64) -> Option<Arc<Client>> {
        lock(&self.map).get(&id).cloned()
    }

    pub(crate) fn send(&self, id: u64, event: HostEvent) -> bool {
        let Some(client) = self.get(id) else {
            return false;
        };
        if is_live(&event) {
            client.outbox.event(event)
        } else {
            client.outbox.reply(&HostFrame::Event(event));
            true
        }
    }

    pub(crate) fn send_always(&self, id: u64, event: HostEvent) {
        if let Some(client) = self.get(id) {
            client.outbox.reply(&HostFrame::Event(event));
        }
    }

    pub(crate) fn reply(&self, id: u64, req: u64, result: Result<Reply, HostError>) {
        if let Some(client) = self.get(id) {
            client.outbox.reply(&HostFrame::Reply { req, result });
        }
    }

    pub(crate) fn broadcast(&self, event: HostEvent) {
        let clients: Vec<Arc<Client>> = lock(&self.map)
            .values()
            .filter(|client| client.class == PeerClass::App)
            .cloned()
            .collect();
        for client in clients {
            if is_live(&event) {
                if !client.outbox.event(event.clone()) {
                    tracing::debug!(
                        queued = client.outbox.queued(),
                        "a slow client missed live output; it re-attaches from where it was"
                    );
                }
            } else {
                client.outbox.reply(&HostFrame::Event(event.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            lock(&self.0).extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn client(class: PeerClass) -> (Arc<Client>, Sink) {
        let sink = Sink::default();
        let outbox = Outbox::start(sink.clone(), crate::outbox::OUTBOX_LIMIT).unwrap();
        (Arc::new(Client { outbox, class }), sink)
    }

    fn flushed(client: &Client) {
        assert!(client.outbox.flush(std::time::Duration::from_secs(5)));
    }

    #[test]
    fn broadcasts_reach_only_misty_itself() {
        let clients = Clients::default();
        let (app, app_sink) = client(PeerClass::App);
        let (tool, tool_sink) = client(PeerClass::Tool);
        let (bridge, bridge_sink) = client(PeerClass::Bridge);
        clients.insert(1, app.clone());
        clients.insert(2, tool.clone());
        clients.insert(3, bridge.clone());
        clients.broadcast(HostEvent::RealtimeMessage {
            text: "{\"type\":\"agent_turn_event\"}".into(),
        });
        clients.broadcast(HostEvent::RunsChanged {
            running: 1,
            waiting: 0,
        });
        for each in [&app, &tool, &bridge] {
            flushed(each);
        }
        assert!(!lock(&app_sink.0).is_empty());
        assert!(lock(&tool_sink.0).is_empty());
        assert!(lock(&bridge_sink.0).is_empty());
    }

    #[test]
    fn a_connection_that_never_said_hello_gets_nothing() {
        let clients = Clients::default();
        let (silent, sink) = client(PeerClass::Bridge);
        clients.broadcast(HostEvent::LeaseLost {
            thread: protocol::ThreadRef {
                space: "s".into(),
                channel: "c".into(),
                thread: "t".into(),
            },
        });
        assert!(!clients.send(
            9,
            HostEvent::TerminalClosed {
                id: "t".into(),
                code: None
            }
        ));
        flushed(&silent);
        assert!(lock(&sink.0).is_empty());
    }
}

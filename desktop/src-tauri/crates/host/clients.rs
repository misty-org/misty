use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use protocol::{HostError, HostEvent, HostFrame, Reply};

use crate::outbox::Outbox;
use crate::peer::PeerClass;

pub(crate) type EventSink = Arc<dyn Fn(HostEvent) + Send + Sync>;

pub(crate) struct Client {
    pub outbox: Outbox,
    pub class: PeerClass,
}

#[derive(Default)]
pub(crate) struct Clients {
    map: Mutex<HashMap<u64, Arc<Client>>>,
    sinks: Mutex<HashMap<u64, EventSink>>,
    broadcast_sinks: Mutex<HashMap<u64, EventSink>>,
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

    pub(crate) fn is_open(&self, id: u64) -> bool {
        lock(&self.map).contains_key(&id)
    }

    /// Whether somebody still hears what is sent to it, as an app here or a device elsewhere.
    pub(crate) fn hears(&self, id: u64) -> bool {
        self.is_open(id) || lock(&self.sinks).contains_key(&id)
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

    /// Tells every open Misty app, and says whether there was one.
    pub(crate) fn tell_apps(&self, event: &HostEvent) -> bool {
        let map = lock(&self.map);
        let mut told = false;
        for client in map.values().filter(|client| client.class == PeerClass::App) {
            client.outbox.reply(&HostFrame::Event(event.clone()));
            told = true;
        }
        told
    }

    fn get(&self, id: u64) -> Option<Arc<Client>> {
        lock(&self.map).get(&id).cloned()
    }

    pub(crate) fn insert_sink(&self, id: u64, sink: EventSink) {
        lock(&self.sinks).insert(id, sink);
    }

    pub(crate) fn remove_sink(&self, id: u64) {
        lock(&self.sinks).remove(&id);
    }

    pub(crate) fn insert_broadcast_sink(&self, id: u64, sink: EventSink) {
        lock(&self.broadcast_sinks).insert(id, sink);
    }

    pub(crate) fn remove_broadcast_sink(&self, id: u64) {
        lock(&self.broadcast_sinks).remove(&id);
    }

    pub(crate) fn send(&self, id: u64, event: HostEvent) -> bool {
        if let Some(client) = self.get(id) {
            if is_live(&event) {
                return client.outbox.event(event);
            }
            client.outbox.reply(&HostFrame::Event(event));
            return true;
        }
        if let Some(sink) = lock(&self.sinks).get(&id).cloned() {
            sink(event);
            return true;
        }
        false
    }

    pub(crate) fn send_always(&self, id: u64, event: HostEvent) {
        if let Some(client) = self.get(id) {
            client.outbox.reply(&HostFrame::Event(event));
            return;
        }
        if let Some(sink) = lock(&self.sinks).get(&id).cloned() {
            sink(event);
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
        let sinks: Vec<EventSink> = lock(&self.broadcast_sinks).values().cloned().collect();
        for sink in sinks {
            sink(event.clone());
        }
    }

    pub(crate) fn broadcast_sinks(&self, event: HostEvent) {
        let sinks: Vec<EventSink> = lock(&self.broadcast_sinks).values().cloned().collect();
        for sink in sinks {
            sink(event.clone());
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
        clients.broadcast(HostEvent::RunsChanged {
            running: 1,
            waiting: 0,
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

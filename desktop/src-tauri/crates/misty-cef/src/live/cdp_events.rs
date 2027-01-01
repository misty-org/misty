//! What a page says over DevTools by itself, for whoever asked to hear it.

use serde::Deserialize;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

/// One DevTools event of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct CdpEvent {
    pub method: String,
    /// The session of the frame it came from. Nothing for the page itself.
    pub session: Option<String>,
    pub params: serde_json::Value,
}

struct Listener {
    tab: String,
    methods: Vec<String>,
    events: UnboundedSender<CdpEvent>,
}

static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());

fn listeners() -> MutexGuard<'static, Vec<Listener>> {
    LISTENERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hears the named events of one page and of the frames in it, from any thread.
///
/// The caller enables the DevTools domain itself. Dropping the receiver ends it, and the channel closes when the page
/// does.
pub fn subscribe_cdp_events(tab: &str, methods: &[&str]) -> UnboundedReceiver<CdpEvent> {
    let (events, receiver) = unbounded_channel();
    let mut listeners = listeners();
    listeners.retain(|listener| !listener.events.is_closed());
    listeners.push(Listener {
        tab: tab.to_owned(),
        methods: methods.iter().map(|method| (*method).to_owned()).collect(),
        events,
    });
    receiver
}

/// The page closed, so its listeners hear no more.
pub(crate) fn forget(tab: &str) {
    listeners().retain(|listener| listener.tab != tab);
}

#[derive(Deserialize)]
struct Named {
    method: String,
}

#[derive(Deserialize)]
struct Whole {
    #[serde(default, rename = "sessionId")]
    session: Option<String>,
    #[serde(default)]
    params: serde_json::Value,
}

/// Hands one raw DevTools message of a page to the listeners that asked for it.
pub(crate) fn deliver(tab: &str, message: &[u8]) {
    // Answers to calls go another way, and may be very large.
    if message.starts_with(b"{\"id\":") {
        return;
    }
    let mut listeners = listeners();
    if !listeners.iter().any(|listener| listener.tab == tab) {
        return;
    }
    let Ok(Named { method }) = serde_json::from_slice::<Named>(message) else {
        return;
    };
    let wants = |listener: &Listener| {
        listener.tab == tab && listener.methods.iter().any(|wanted| *wanted == method)
    };
    if !listeners.iter().any(wants) {
        return;
    }
    let Ok(Whole { session, params }) = serde_json::from_slice::<Whole>(message) else {
        return;
    };
    let event = CdpEvent {
        method: method.clone(),
        session,
        params,
    };
    listeners.retain(|listener| !wants(listener) || listener.events.send(event.clone()).is_ok());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::sync::mpsc::error::TryRecvError;

    #[test]
    fn a_listener_hears_only_its_page_and_its_events() {
        let mut events = subscribe_cdp_events("heard", &["Page.loadEventFired"]);
        deliver(
            "other",
            br#"{"method":"Page.loadEventFired","params":{"timestamp":1}}"#,
        );
        deliver("heard", br#"{"method":"Network.dataReceived","params":{}}"#);
        deliver("heard", br#"{"id":4,"result":{}}"#);
        assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
        deliver(
            "heard",
            br#"{"method":"Page.loadEventFired","params":{"timestamp":2},"sessionId":"frame"}"#,
        );
        assert_eq!(
            events.try_recv(),
            Ok(CdpEvent {
                method: "Page.loadEventFired".to_owned(),
                session: Some("frame".to_owned()),
                params: json!({ "timestamp": 2 }),
            })
        );
        forget("heard");
        assert_eq!(events.try_recv(), Err(TryRecvError::Disconnected));
    }

    #[test]
    fn a_dropped_receiver_ends_its_listener() {
        drop(subscribe_cdp_events("dropped", &["Page.frameNavigated"]));
        deliver("dropped", br#"{"method":"Page.frameNavigated"}"#);
        assert!(!listeners().iter().any(|listener| listener.tab == "dropped"));
    }
}

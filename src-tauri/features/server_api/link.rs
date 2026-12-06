use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use super::Server;

const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(60);

#[derive(Default)]
struct NativeLink {
    send: Mutex<Option<mpsc::UnboundedSender<String>>>,
}

impl NativeLink {
    fn set(&self, send: Option<mpsc::UnboundedSender<String>>) {
        *self
            .send
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = send;
    }
}

impl super::Link for NativeLink {
    fn send(&self, message: Value) -> bool {
        self.send
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .is_some_and(|send| send.send(message.to_string()).is_ok())
    }
}

static TASK: Mutex<Option<tauri::async_runtime::JoinHandle<()>>> = Mutex::new(None);

fn socket_url(base: &url::Url, ticket: &str) -> Option<url::Url> {
    let mut url = base.clone();
    let scheme = match base.scheme() {
        "https" => "wss",
        "http" => "ws",
        _ => return None,
    };
    url.set_scheme(scheme).ok()?;
    url.set_path(&format!("{}/realtime", base.path().trim_end_matches('/')));
    url.query_pairs_mut()
        .clear()
        .append_pair("ticket", ticket)
        .append_pair("live", "1")
        .append_pair("only", "device.");
    Some(url)
}

async fn ticket(server: &Server) -> Option<String> {
    let answer: Value = server
        .json(
            reqwest::Method::POST,
            "/realtime/tickets",
            Some(json!({ "after": -1 })),
        )
        .await
        .ok()?;
    answer["ticket"].as_str().map(str::to_owned)
}

async fn connect_once(
    server: &Server,
    link: &Arc<NativeLink>,
    up: &(dyn Fn() + Sync),
    heard: &(dyn Fn(&Value) + Sync),
) -> bool {
    let Some(ticket) = ticket(server).await else {
        return false;
    };
    let Some(url) = socket_url(server.base(), &ticket) else {
        return false;
    };
    let Ok((socket, _)) = tokio_tungstenite::connect_async(url.as_str()).await else {
        return false;
    };
    let (mut write, mut read) = socket.split();
    let (send, mut outgoing) = mpsc::unbounded_channel::<String>();
    link.set(Some(send));
    up();
    loop {
        tokio::select! {
            incoming = read.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    if let Ok(message) = serde_json::from_str::<Value>(text.as_str()) {
                        heard(&message);
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            out = outgoing.recv() => match out {
                Some(text) => {
                    if write.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                None => break,
            },
        }
    }
    link.set(None);
    true
}

pub(super) fn start(base: url::Url, account: String) {
    stop();
    let Ok(server) = Server::new(base, account.clone()) else {
        return;
    };
    let link = Arc::new(NativeLink::default());
    if let Some((device, name)) = super::device() {
        crate::sources_app::start_peers(
            &account,
            &device,
            &name,
            link.clone() as Arc<dyn super::Link>,
        );
    }
    let task = tauri::async_runtime::spawn(async move {
        let mut wait = FIRST_WAIT;
        loop {
            let up = || {
                crate::sources_app::link_up();
                crate::project_repo::turns::connection(true);
            };
            let heard = crate::sources_app::heard;
            let connected = connect_once(&server, &link, &up, &heard).await;
            crate::project_repo::turns::connection(false);
            if connected {
                wait = FIRST_WAIT;
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(LONGEST_WAIT);
        }
    });
    *TASK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(task);
}

pub(super) fn stop() {
    if let Some(task) = TASK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
    {
        task.abort();
    }
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod link_tests;

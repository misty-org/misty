//! Host-to-App RPC channel for Bot browser actions and background card signing (`AppAsk`).
//!
//! Sends `HostEvent::AppCall { id, ask }` to the open Misty desktop app on this computer
//! and waits for `ClientMessage::AppCallAnswer { id, result }`.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use misty_core::protocol::agent_runs::{self, AppAsk};
use misty_core::protocol::HostEvent;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::host::clients::Clients;
use crate::host::mcp::mcp_call::{change_sent, note_unreachable};
use crate::host::mcp::mcp_server::WINDOW_CLOSED_MESSAGE;
use crate::host::remote::remote_control::random_id;

/// Maximum base64 length of a single image returned from the desktop app (matches `bot_pages::read::MOST_PICTURE`).
pub(crate) const MOST_PICTURE_BASE64: usize = 1_200_000;

/// An image returned alongside structured tool data (rendered as an MCP `image` content block).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AppCallImage {
    pub data_base64: String,
    pub mime_type: String,
}

/// Structured reply from an `AppAsk` call, separating metadata JSON from any attached images.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AppCallOutput {
    pub data: Value,
    pub images: Vec<AppCallImage>,
}

/// Extracts image payloads (e.g. `browser.visual`'s `{"image":{"data","mime"}}`, `dataUrl`, or MCP
/// `content` image blocks) from an app reply while keeping the size cap intact.
pub(crate) fn parse_structured_reply(raw: &str) -> Result<AppCallOutput, String> {
    let mut value = serde_json::from_str::<Value>(raw).unwrap_or_else(|_| json!({ "text": raw }));
    let mut images = Vec::new();

    if let Some(obj) = value.as_object_mut() {
        // 1. `bot_pages::read::picture` returns `{ "image": { "data": "<base64>", "mime": "image/jpeg" } }`
        //    or `{ "image": { "dataUrl": "data:image/png;base64,..." } }`.
        if let Some(img_val) = obj.remove("image") {
            if let Some((data_base64, mime_type)) = decode_image_field(&img_val)? {
                let byte_size = approx_base64_bytes(&data_base64);
                obj.insert("mimeType".into(), json!(mime_type));
                obj.insert("byteSize".into(), json!(byte_size));
                images.push(AppCallImage {
                    data_base64,
                    mime_type,
                });
            } else {
                obj.insert("image".into(), img_val);
            }
        }
        // 2. Pre-formed MCP `content` array with `{ "type": "image", "data": ..., "mimeType": ... }`.
        if let Some(blocks) = obj.get("content").and_then(Value::as_array) {
            for block in blocks {
                if block["type"].as_str() == Some("image") {
                    if let Some(data) = block["data"].as_str().filter(|s| !s.is_empty()) {
                        if data.len() > MOST_PICTURE_BASE64 {
                            return Err(
                                "The picture of this page is too large. Read the page instead."
                                    .into(),
                            );
                        }
                        let mime = block["mimeType"]
                            .as_str()
                            .or_else(|| block["mime"].as_str())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or("image/png")
                            .to_owned();
                        images.push(AppCallImage {
                            data_base64: data.to_owned(),
                            mime_type: mime,
                        });
                    }
                }
            }
        }
    }

    Ok(AppCallOutput {
        data: value,
        images,
    })
}

fn decode_image_field(img_val: &Value) -> Result<Option<(String, String)>, String> {
    if let Some(data) = img_val["data"].as_str().filter(|s| !s.is_empty()) {
        if data.len() > MOST_PICTURE_BASE64 {
            return Err("The picture of this page is too large. Read the page instead.".into());
        }
        let mime = img_val["mime"]
            .as_str()
            .or_else(|| img_val["mimeType"].as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("image/jpeg")
            .to_owned();
        return Ok(Some((data.to_owned(), mime)));
    }
    if let Some(data_url) = img_val["dataUrl"].as_str() {
        if let Some((header, b64)) = data_url
            .strip_prefix("data:")
            .and_then(|s| s.split_once(";base64,"))
        {
            if !b64.is_empty() {
                if b64.len() > MOST_PICTURE_BASE64 {
                    return Err(
                        "The picture of this page is too large. Read the page instead.".into(),
                    );
                }
                let mime = if header.trim().is_empty() {
                    "image/png".to_owned()
                } else {
                    header.trim().to_owned()
                };
                return Ok(Some((b64.to_owned(), mime)));
            }
        }
    }
    Ok(None)
}

fn approx_base64_bytes(b64: &str) -> usize {
    let trimmed = b64.trim();
    let pad = trimmed.bytes().rev().take(2).filter(|&b| b == b'=').count();
    (trimmed.len() * 3 / 4).saturating_sub(pad)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
pub(crate) struct AppCalls {
    pending: Mutex<HashMap<String, oneshot::Sender<Result<String, String>>>>,
}

/// One question to the app. Given up on, it is taken back, so the app doesn't do what nobody waits for anymore.
struct Asking<'a> {
    calls: &'a AppCalls,
    clients: &'a Clients,
    id: String,
    over: bool,
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        lock(&self.calls.pending).remove(&self.id);
        if !self.over {
            self.clients.tell_apps(&HostEvent::AppCall {
                id: random_id("acall_"),
                ask: agent_runs::write(&AppAsk::Withdraw {
                    id: self.id.clone(),
                }),
            });
        }
    }
}

impl AppCalls {
    /// Asks the open Misty app on this computer to do something and waits up to `timeout`.
    pub(crate) async fn ask(
        &self,
        clients: &Clients,
        ask: &AppAsk,
        timeout: Duration,
    ) -> Result<String, String> {
        let (tx, rx) = oneshot::channel();
        let mut asking = Asking {
            calls: self,
            clients,
            id: random_id("acall_"),
            over: false,
        };
        lock(&self.pending).insert(asking.id.clone(), tx);

        let told = clients.tell_apps(&HostEvent::AppCall {
            id: asking.id.clone(),
            ask: agent_runs::write(ask),
        });
        if !told {
            asking.over = true;
            note_unreachable();
            return Err(WINDOW_CLOSED_MESSAGE.into());
        }

        let sent = change_sent(false);
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(result)) => {
                asking.over = true;
                sent.answered();
                result
            }
            Ok(Err(_)) => {
                asking.over = true;
                note_unreachable();
                Err("Misty closed before it answered.".into())
            }
            Err(_) => {
                note_unreachable();
                Err("Misty took too long to answer.".into())
            }
        }
    }

    /// Sends an `AppAsk` and parses structured JSON + any attached images (enforcing the picture cap).
    pub(crate) async fn ask_structured(
        &self,
        clients: &Clients,
        ask: &AppAsk,
        timeout: Duration,
    ) -> Result<AppCallOutput, String> {
        let raw = self.ask(clients, ask, timeout).await?;
        parse_structured_reply(&raw)
    }

    /// Delivers the desktop app's `ClientMessage::AppCallAnswer` back to the waiting caller.
    pub(crate) fn answer(&self, id: &str, result: Result<String, String>) {
        if let Some(tx) = lock(&self.pending).remove(id) {
            let _ = tx.send(result);
        }
    }

    /// Fails all waiting calls immediately when the last desktop app window disconnects.
    pub(crate) fn apps_gone(&self) {
        lock(&self.pending).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::clients::Client;
    use crate::host::remote::peer::PeerClass;
    use crate::host::runs::outbox::{Outbox, OUTBOX_LIMIT};
    use std::sync::Arc;

    #[derive(Clone, Default)]
    struct Wire(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Wire {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            lock(&self.0).extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn round_trips_app_call_and_fails_when_app_closed() {
        let calls = Arc::new(AppCalls::default());
        let clients = Arc::new(Clients::default());
        let ask = AppAsk::BrowserDone {
            account: "acc_1".into(),
            bot_id: "bot_1".into(),
            job_id: "job_1".into(),
        };

        // No app connected -> immediate error.
        assert!(calls
            .ask(&clients, &ask, Duration::from_secs(1))
            .await
            .is_err());

        // Connect an app client and answer the call.
        let wire = Wire::default();
        let outbox = Outbox::start(wire.clone(), OUTBOX_LIMIT).unwrap();
        let client = Arc::new(Client {
            outbox,
            class: PeerClass::App,
        });
        clients.insert(1, Arc::clone(&client));

        let calls_bg = Arc::clone(&calls);
        let clients_bg = Arc::clone(&clients);
        let ask_bg = ask.clone();
        let handle = tokio::spawn(async move {
            calls_bg
                .ask(&clients_bg, &ask_bg, Duration::from_secs(5))
                .await
        });

        // Wait briefly for the event to be written to the outbox.
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(client.outbox.flush(Duration::from_secs(2)));
        let raw = std::mem::take(&mut *lock(&wire.0));
        let mut slice: &[u8] = &raw;
        let frame: misty_core::protocol::HostFrame = misty_core::protocol::wire::read_message(
            &mut slice,
            misty_core::protocol::wire::MAX_FRAME,
        )
        .unwrap();
        let call_id = match frame {
            misty_core::protocol::HostFrame::Event(misty_core::protocol::HostEvent::AppCall {
                id,
                ..
            }) => id,
            other => panic!("unexpected frame: {other:?}"),
        };
        calls.answer(&call_id, Ok(r#"{"ok":true}"#.into()));
        assert_eq!(handle.await.unwrap().unwrap(), r#"{"ok":true}"#);
    }

    #[test]
    fn extracts_browser_picture_as_structured_image_and_enforces_size_cap() {
        let ok = parse_structured_reply(
            r#"{"tabId":"tab_1","url":"https://example.com","image":{"data":"AQID","mime":"image/jpeg"}}"#,
        )
        .unwrap();
        assert_eq!(ok.images.len(), 1);
        assert_eq!(ok.images[0].data_base64, "AQID");
        assert_eq!(ok.images[0].mime_type, "image/jpeg");
        assert_eq!(ok.data["tabId"], "tab_1");
        assert_eq!(ok.data["mimeType"], "image/jpeg");
        assert!(ok.data.get("image").is_none());

        let too_big = format!(
            r#"{{"tabId":"tab_1","image":{{"data":"{}","mime":"image/jpeg"}}}}"#,
            "A".repeat(MOST_PICTURE_BASE64 + 1)
        );
        assert!(parse_structured_reply(&too_big).is_err());
    }
}

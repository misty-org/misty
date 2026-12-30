use std::time::{Duration, Instant};

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use super::owner_session::{read_json, Caller};
use crate::host::remote::realtime::{
    endpoint, http_client, open_socket, send_proved, Call, Failure, REQUEST_TIMEOUT,
};

/// The server says something at least every 25 seconds.
const SILENCE: Duration = Duration::from_secs(60);
const GRACE: Duration = Duration::from_secs(30);
const MOST_WAIT: u64 = 60 * 60;
const MOST_EVENTS: usize = 64 * 1024;
const FIRST_RETRY: Duration = Duration::from_millis(500);
const LAST_RETRY: Duration = Duration::from_secs(5);
pub(super) const UNREADABLE: &str = "the server's answer isn't one Misty can read";

#[derive(Debug)]
pub(super) struct Started {
    id: String,
    pub code: String,
    pub link: String,
    seconds: u64,
}

pub(super) struct Tokens {
    pub access: String,
    pub refresh: String,
}

pub(super) enum Hello {
    Known,
    /// The account already ties this device id to something else.
    Taken,
}

pub(super) fn said(failure: Failure) -> String {
    match failure {
        Failure::SignedOut => "the server ended the sign-in".into(),
        Failure::Server(error) => error,
        refused @ Failure::Refused(_) => refused.to_string(),
    }
}

pub(super) fn text_of<'a>(answer: &'a Value, name: &str) -> Result<&'a str, String> {
    answer[name]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| UNREADABLE.to_owned())
}

pub(super) async fn start(caller: &Caller, name: &str) -> Result<Started, String> {
    let response = caller
        .send(
            reqwest::Method::POST,
            "/auth/device",
            None,
            &json!({ "name": name, "client": "cli" }),
        )
        .await
        .map_err(said)?;
    match response.status().as_u16() {
        200..=299 => {}
        429 => {
            return Err(
                "the server is limiting sign-ins from here; try again in a few minutes".into(),
            )
        }
        status => return Err(format!("the server didn't start a sign-in ({status})")),
    }
    let answer = read_json(response).await.map_err(said)?;
    let id = text_of(&answer, "id")?;
    if id.len() > 128
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err(UNREADABLE.into());
    }
    Ok(Started {
        id: id.to_owned(),
        code: text_of(&answer, "user_code")?.to_owned(),
        link: answer["verification_url"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        seconds: answer["expires_in"]
            .as_u64()
            .unwrap_or(600)
            .clamp(1, MOST_WAIT),
    })
}

/// Waits for the owner's answer. A lost connection is opened again until the code expires.
pub(super) async fn wait(caller: &Caller, started: &Started) -> Result<Tokens, String> {
    let deadline = Instant::now() + Duration::from_secs(started.seconds) + GRACE;
    let http = http_client()
        .read_timeout(SILENCE)
        .build()
        .map_err(|error| error.to_string())?;
    let mut delay = FIRST_RETRY;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match tokio::time::timeout(left, listen(caller, &http, &started.id)).await {
            Ok(Ok(Some(tokens))) => return Ok(tokens),
            Ok(Ok(None)) => {}
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err(expired()),
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(LAST_RETRY);
    }
}

fn expired() -> String {
    "the code expired before it was approved; sign in again".into()
}

/// None when the connection was lost before the owner answered.
async fn listen(
    caller: &Caller,
    http: &reqwest::Client,
    id: &str,
) -> Result<Option<Tokens>, String> {
    let url = endpoint(&caller.base, &format!("/auth/device/{id}"));
    let opened = send_proved(
        http,
        &caller.key,
        &caller.nonce,
        Call {
            method: reqwest::Method::GET,
            url: &url,
            credential: None,
            access: None,
            body: &Value::Null,
        },
    )
    .await;
    let Ok(mut response) = opened else {
        return Ok(None);
    };
    match response.status().as_u16() {
        200 => {}
        404 => return Err("the code is no longer valid; sign in again".into()),
        408 | 429 | 500..=599 => return Ok(None),
        status => return Err(format!("the server refused the sign-in ({status})")),
    }
    let mut events = Vec::new();
    while let Ok(Some(chunk)) = response.chunk().await {
        events.extend_from_slice(&chunk);
        while let Some(end) = events.windows(2).position(|pair| pair == b"\n\n") {
            let event: Vec<u8> = events.drain(..end + 2).collect();
            if let Some(answer) = read_event(&String::from_utf8_lossy(&event)) {
                return answer.map(Some);
            }
        }
        if events.len() > MOST_EVENTS {
            return Err(UNREADABLE.into());
        }
    }
    Ok(None)
}

fn read_event(event: &str) -> Option<Result<Tokens, String>> {
    let mut kind = "";
    let mut data = String::new();
    for line in event.lines() {
        if let Some(value) = line.strip_prefix("event:") {
            kind = value.trim();
        } else if let Some(value) = line.strip_prefix("data:") {
            data.push_str(value.trim());
        }
    }
    match kind {
        "approved" => {
            let answer: Value = serde_json::from_str(&data).unwrap_or_default();
            Some((|| {
                Ok(Tokens {
                    access: text_of(&answer, "access_token")?.to_owned(),
                    refresh: text_of(&answer, "refresh_token")?.to_owned(),
                })
            })())
        }
        "refused" => Some(Err("the sign-in was refused in Misty".into())),
        "expired" => Some(Err(expired())),
        _ => None,
    }
}

/// The account's id and the name it shows.
pub(super) async fn who(caller: &Caller, access: &str) -> Result<(String, String), String> {
    let response = caller
        .send(reqwest::Method::GET, "/me", Some(access), &Value::Null)
        .await
        .map_err(said)?;
    if !response.status().is_success() {
        return Err(format!(
            "the server didn't say whose account this is ({})",
            response.status()
        ));
    }
    let answer = read_json(response).await.map_err(said)?;
    let id = text_of(&answer, "id")?.to_owned();
    let name = answer["username"].as_str().unwrap_or(&id).to_owned();
    Ok((id, name))
}

/// Adds this computer to the account's devices. The server ties a session to its device only over
/// that session's own realtime connection, and the host's session then takes the same device.
pub(super) async fn say_hello(
    caller: &Caller,
    access: &str,
    device_id: &str,
    name: &str,
) -> Result<Hello, String> {
    let response = caller
        .send(
            reqwest::Method::POST,
            "/realtime/tickets",
            Some(access),
            &json!({}),
        )
        .await
        .map_err(said)?;
    if !response.status().is_success() {
        return Err(format!(
            "the server didn't let this computer connect ({})",
            response.status()
        ));
    }
    let answer = read_json(response).await.map_err(said)?;
    let ticket = text_of(&answer, "ticket")?;
    let mut socket = open_socket(&caller.base, ticket, false, &caller.key, &caller.nonce)
        .await
        .map_err(said)?;
    let hello = json!({
        "type": "device.hello",
        "device_id": device_id,
        "name": name,
        "platform": std::env::consts::OS,
    });
    // The server says only when it refuses a device, and it answers in order.
    for message in [hello, json!({ "type": "ping" })] {
        socket
            .send(Message::Text(message.to_string().into()))
            .await
            .map_err(|_| "the connection to the server was lost".to_owned())?;
    }
    let heard = tokio::time::timeout(REQUEST_TIMEOUT, async {
        while let Some(Ok(message)) = socket.next().await {
            let Message::Text(text) = message else {
                continue;
            };
            let frame: Value = serde_json::from_str(&text).unwrap_or_default();
            match frame["type"].as_str() {
                Some("pong") => return Ok(Hello::Known),
                Some("device.refused") => return refusal(frame["code"].as_str()),
                _ => {}
            }
        }
        Err("the connection to the server was lost".to_owned())
    })
    .await
    .unwrap_or_else(|_| Err("the server took too long to answer".into()));
    let _ = socket.close(None).await;
    heard
}

fn refusal(code: Option<&str>) -> Result<Hello, String> {
    match code {
        Some("device_mismatch") => Ok(Hello::Taken),
        Some("device_limit_reached") => {
            Err("the account has as many devices as it may; remove one in Misty first".into())
        }
        _ => Err("the server didn't add this computer to the account".into()),
    }
}

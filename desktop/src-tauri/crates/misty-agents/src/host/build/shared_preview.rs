//! Opens the app of someone else's chat in this person's own Browser. The page's address leads to this computer only. A
//! door here passes each request on through Misty's signed-in connection, and the chat's owner's computer checks it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Router;
use base64::Engine as _;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::Notify;

use super::RemoteControl;
use crate::host::remote::remote_control::random_id;

const IDLE: Duration = Duration::from_secs(30 * 60);
const MOST_DOORS: usize = 8;
/// What fits in one request to the owner's computer, with its headers.
const MOST_SENT: usize = 7 << 10;
const KEY_COOKIE: &str = "misty_preview_key";
const KEY_PARAM: &str = "misty_preview_key";
const SENT_HEADERS: [&str; 10] = [
    "accept",
    "accept-language",
    "content-type",
    "range",
    "if-none-match",
    "if-modified-since",
    "x-requested-with",
    "cookie",
    "next-action",
    "rsc",
];

struct Door {
    control: std::sync::Weak<RemoteControl>,
    account: String,
    conversation: String,
    preview: String,
    /// The name this door answers to. Each has its own, so the cookies of one app never reach another.
    host: String,
    key: String,
    used: Mutex<Instant>,
    closed: Notify,
}

#[derive(Default)]
pub(crate) struct Doors {
    open: Arc<Mutex<HashMap<(String, String), Arc<Door>>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Door {
    fn address(&self) -> String {
        format!("http://{}/?{KEY_PARAM}={}", self.host, self.key)
    }
}

pub(super) async fn open(
    control: &Arc<RemoteControl>,
    conversation: &str,
    preview: &str,
) -> Result<Value, String> {
    let name = (conversation.to_owned(), preview.to_owned());
    let doors = control.build.sharing.doors.open.clone();
    if let Some(door) = lock(&doors)
        .get(&name)
        .filter(|door| door.account == control.account_id())
    {
        *lock(&door.used) = Instant::now();
        return Ok(json!({ "url": door.address() }));
    }
    if lock(&doors).len() >= MOST_DOORS {
        return Err("Too many shared previews are open. Close one first.".into());
    }
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| error.to_string())?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let door = Arc::new(Door {
        control: Arc::downgrade(control),
        account: control.account_id(),
        conversation: conversation.to_owned(),
        preview: preview.to_owned(),
        host: format!("{}.localhost:{port}", random_id("p-")),
        key: random_id("k"),
        used: Mutex::new(Instant::now()),
        closed: Notify::new(),
    });
    if let Some(before) = lock(&doors).insert(name.clone(), door.clone()) {
        before.closed.notify_one();
    }
    let address = door.address();
    let router = Router::new().fallback(pass_on).with_state(door.clone());
    control.runtime.spawn(async move {
        let done = {
            let door = door.clone();
            async move {
                loop {
                    let left = IDLE.saturating_sub(lock(&door.used).elapsed());
                    if left.is_zero() {
                        return;
                    }
                    tokio::select! {
                        () = tokio::time::sleep(left) => {}
                        () = door.closed.notified() => return,
                    }
                }
            }
        };
        if let Err(error) = axum::serve(listener, router)
            .with_graceful_shutdown(done)
            .await
        {
            tracing::warn!(%error, "a shared preview ended");
        }
        let mut doors = lock(&doors);
        if doors
            .get(&name)
            .is_some_and(|kept| Arc::ptr_eq(kept, &door))
        {
            doors.remove(&name);
        }
    });
    Ok(json!({ "url": address }))
}

fn say(status: StatusCode, why: &'static str) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store")], why).into_response()
}

fn cookies(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .map(|cookie| cookie.trim().to_owned())
        .filter(|cookie| !cookie.is_empty())
        .collect()
}

async fn pass_on(State(door): State<Arc<Door>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    // A web page that points its own name at this computer is refused here.
    if parts
        .headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        != Some(door.host.as_str())
    {
        return say(StatusCode::FORBIDDEN, "This address isn't for that.");
    }
    let path = parts.uri.path_and_query().map_or("/", |path| path.as_str());
    if path == format!("/?{KEY_PARAM}={}", door.key) {
        let kept = format!(
            "{KEY_COOKIE}={}; Path=/; HttpOnly; SameSite=Strict",
            door.key
        );
        return (
            StatusCode::SEE_OTHER,
            [
                (header::LOCATION, "/".to_owned()),
                (header::SET_COOKIE, kept),
            ],
        )
            .into_response();
    }
    let mut cookies = cookies(&parts.headers);
    let key = format!("{KEY_COOKIE}={}", door.key);
    if !cookies.contains(&key) {
        return say(
            StatusCode::FORBIDDEN,
            "Open this preview from its chat in Misty.",
        );
    }
    cookies.retain(|cookie| !cookie.starts_with(KEY_COOKIE));
    // Another website can't post into the app through this person's Browser.
    let own = format!("http://{}", door.host);
    if parts
        .headers
        .get(header::ORIGIN)
        .is_some_and(|origin| origin.to_str().ok() != Some(own.as_str()))
    {
        return say(StatusCode::FORBIDDEN, "This address isn't for that.");
    }
    *lock(&door.used) = Instant::now();
    let Some(control) = door
        .control
        .upgrade()
        .filter(|control| control.account_id() == door.account)
    else {
        door.closed.notify_one();
        return say(
            StatusCode::FORBIDDEN,
            "Open this preview from its chat in Misty.",
        );
    };
    let Ok(body) = to_bytes(body, MOST_SENT).await else {
        return say(
            StatusCode::PAYLOAD_TOO_LARGE,
            "That is too much to send to a shared preview.",
        );
    };
    let mut headers = serde_json::Map::new();
    for name in SENT_HEADERS {
        let value = if name == "cookie" {
            Some(cookies.join("; ")).filter(|value| !value.is_empty())
        } else {
            parts
                .headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        if let Some(value) = value {
            headers.insert(name.to_owned(), json!(value));
        }
    }
    let answer = control
        .realtime
        .call(
            &format!("/me/shared-build-chats/{}/preview", super::sharing::encoded(&door.conversation)),
            json!({
                "request_id": random_id("prev_"), "preview_id": door.preview, "method": parts.method.as_str(),
                "path": path, "headers": headers, "body": base64::engine::general_purpose::STANDARD.encode(&body),
            }),
        )
        .await;
    match answer {
        Ok(answer) => given(&answer).unwrap_or_else(|| {
            say(
                StatusCode::BAD_GATEWAY,
                "The app's answer couldn't be read.",
            )
        }),
        Err(error) => {
            if matches!(error.status(), Some(403 | 404 | 409)) {
                door.closed.notify_one();
            }
            say(StatusCode::BAD_GATEWAY, super::sharing::plain(&error))
        }
    }
}

fn given(answer: &Value) -> Option<Response> {
    let status = StatusCode::from_u16(u16::try_from(answer["status"].as_u64()?).ok()?).ok()?;
    let body = base64::engine::general_purpose::STANDARD
        .decode(answer["body"].as_str()?)
        .ok()?;
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    for pair in answer["headers"].as_array()? {
        let (name, value) = (pair[0].as_str()?, pair[1].as_str()?);
        let value = if name == "location" {
            here(value)
        } else {
            value.to_owned()
        };
        if let (Ok(name), Ok(value)) = (name.parse::<HeaderName>(), value.parse::<HeaderValue>()) {
            response.headers_mut().append(name, value);
        }
    }
    Some(response)
}

/// The app names its own address on the owner's computer. Here the same page has this door's address.
fn here(location: &str) -> String {
    match url::Url::parse(location) {
        Ok(url) if matches!(url.host_str(), Some("localhost" | "127.0.0.1")) => {
            let mut path = url[url::Position::BeforePath..].to_owned();
            if !path.starts_with('/') || path.starts_with("//") {
                path = "/".into();
            }
            path
        }
        _ => location.to_owned(),
    }
}

//! One request: what is sent with it, the token it needs, and what is kept from the answer.

use crate::{
    device, keys,
    tokens::{self, Pair},
    Problem,
};
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use reqwest::{
    header::{
        HeaderMap, HeaderName, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE, LOCATION,
        WWW_AUTHENTICATE,
    },
    Method, Response, StatusCode,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Duration,
};
use tokio::sync::Mutex as TurnMutex;
use url::Url;

const CONNECT: Duration = Duration::from_secs(15);
const ANSWER: Duration = Duration::from_secs(30);
const REFRESH: Duration = Duration::from_secs(15);
/// iOS closes idle connections while the app is away, so none is kept for long.
const IDLE: Duration = Duration::from_secs(20);
const SIGN_OUT: Duration = Duration::from_secs(5);
const LONGEST_NONCE: usize = 64;
const MAX_EVENT_BUFFER: usize = 256 << 10;

const SESSION_ENDED: &str = "x-misty-session-ended";
const ACCESS: &str = "x-misty-access-token";
const REFRESH_TOKEN: &str = "x-misty-refresh-token";
/// The answer isn't the file but a link to it.
const SIGNED_DOWNLOAD: &str = "x-misty-signed-download";

/// What the app asks for. `path` is under the server's API, such as `/me`.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Ask {
    pub base: String,
    /// Whose session it goes with. Without one, only what is open to everyone can be asked.
    pub account: String,
    pub method: String,
    pub path: String,
    pub body: Option<Value>,
    /// Base64-encoded raw request bytes (for binary uploads such as queued attachments).
    pub bytes_base64: Option<String>,
    /// Additional safe request headers (e.g. Content-Type, Idempotency-Key).
    pub headers: Option<HashMap<String, String>>,
    /// A PNG to send as the body.
    pub picture: Option<String>,
    /// Where to write the answer, instead of giving it back.
    pub save_to: Option<String>,
    /// Names something made only once, however many times it is asked for.
    pub once: Option<String>,
    pub seconds: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Access,
    Refresh,
    Neither,
}

#[derive(Clone)]
pub struct Outgoing {
    pub method: Method,
    pub url: Url,
    pub origin: String,
    /// Which session's token goes with it.
    pub slot: String,
    pub body: Option<(String, Vec<u8>)>,
    pub extra_headers: Vec<(String, String)>,
    pub token: Token,
    pub once: Option<String>,
    /// None waits as long as the server keeps talking.
    pub time: Option<Duration>,
}

pub struct Answer {
    pub status: u16,
    pub body: Value,
    pub retry_after: Option<u64>,
    /// That account isn't signed in on this phone any more.
    pub ended: bool,
    /// Who was let in, when this answer signed someone in.
    pub account: Option<String>,
}

impl Answer {
    pub fn told(self) -> Value {
        json!({ "status": self.status, "body": self.body, "retryAfter": self.retry_after, "ended": self.ended, "account": self.account })
    }
}

/// Asked for before anyone is signed in, so no token goes with them.
const OPEN: [&str; 8] = [
    "/health",
    "/login",
    "/register",
    "/auth/device",
    "/auth/second-factor",
    "/auth/forgot-password",
    "/auth/refresh",
    // Someone signed in proves with it who they are, and then it goes with their token.
    "/auth/google",
];
/// The ones whose answer signs this phone in.
const SIGNS_IN: [&str; 4] = ["/login", "/register", "/auth/second-factor", GOOGLE_DONE];
/// It lets someone in, or answers with a proof that whoever is signed in already is still there.
const GOOGLE_DONE: &str = "/auth/google/complete";

const RESERVED_HEADERS: [&str; 9] = [
    "authorization",
    "dpop",
    "cookie",
    "host",
    "x-misty-platform",
    "x-misty-app-version",
    "x-misty-token-transport",
    "x-misty-csrf",
    "x-misty-device",
];

static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static NONCES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static REFRESHING: TurnMutex<()> = TurnMutex::const_new(());

/// The desktop's TLS uses *ring* too. Newer versions of rustls warn that it has no post-quantum keys.
pub fn prepare_tls() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn platform_header() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

fn client() -> Result<&'static reqwest::Client, Problem> {
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    prepare_tls();
    let made = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT)
        .pool_idle_timeout(IDLE)
        .build()
        .map_err(|_| Problem::Invalid("No connection can be made"))?;
    Ok(CLIENT.get_or_init(|| made))
}

/// Joins a server's address and a path, and refuses one that would leave that server.
pub fn address(base: &str, path: &str) -> Result<(Url, String), Problem> {
    const WRONG: Problem = Problem::Invalid("That isn't a server's address");
    let base = base.trim_end_matches('/');
    let server = Url::parse(base).map_err(|_| WRONG)?;
    let safe = match server.scheme() {
        "https" => server.host_str().is_some(),
        // A server being developed on the computer the simulator runs on.
        "http" => matches!(server.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")),
        _ => false,
    };
    if !safe || !server.username().is_empty() || server.password().is_some() {
        return Err(WRONG);
    }
    let url = Url::parse(&format!("{base}{path}")).map_err(|_| WRONG)?;
    let inside = url
        .path()
        .starts_with(&format!("{}/", server.path().trim_end_matches('/')));
    if !path.starts_with('/') || url.origin() != server.origin() || !inside {
        return Err(WRONG);
    }
    let origin = server.origin().ascii_serialization();
    Ok((url, origin))
}

fn prepared(outgoing: &Outgoing) -> Result<reqwest::RequestBuilder, Problem> {
    let about = device::about();
    let mut request = client()?
        .request(outgoing.method.clone(), outgoing.url.clone())
        .header("X-Misty-Platform", platform_header())
        .header("X-Misty-App-Version", about.version)
        .header("X-Misty-Token-Transport", "bearer")
        .header("X-Misty-CSRF", "1");
    if let Some(id) = device::id() {
        request = request.header("X-Misty-Device", id);
        if !about.name.is_empty() {
            let name = percent_encoding::utf8_percent_encode(
                &about.name,
                percent_encoding::NON_ALPHANUMERIC,
            );
            request = request.header("X-Misty-Device-Name", name.to_string());
        }
    }
    let pair = match outgoing.token {
        Token::Neither => None,
        Token::Access | Token::Refresh => tokens::of(&outgoing.slot)?,
    };
    let (credential, bound) = match (&pair, outgoing.token) {
        (Some(pair), Token::Access) => (Some(&pair.access), Some(pair.access.as_str())),
        (Some(pair), Token::Refresh) => (Some(&pair.refresh), None),
        _ => (None, None),
    };
    let nonce = kept_nonce(&outgoing.origin);
    let proof = keys::proof(
        &outgoing.origin,
        outgoing.method.as_str(),
        outgoing.url.as_str(),
        bound,
        nonce.as_deref(),
    )?;
    request = request.header(misty_core::auth::HEADER, secret(&proof)?);
    if let Some(credential) = credential {
        request = request.header(
            AUTHORIZATION,
            secret(&format!("{} {credential}", misty_core::auth::SCHEME))?,
        );
    }
    for (name, value) in &outgoing.extra_headers {
        let lower = name.to_ascii_lowercase();
        if RESERVED_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        let header_name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| Problem::Invalid("A header name couldn't be read"))?;
        let header_value = HeaderValue::from_str(value)
            .map_err(|_| Problem::Invalid("A header couldn't be made"))?;
        request = request.header(header_name, header_value);
    }
    if let Some((kind, body)) = &outgoing.body {
        request = request
            .header(CONTENT_TYPE, kind.as_str())
            .body(body.clone());
    }
    if let Some(once) = &outgoing.once {
        request = request.header("Idempotency-Key", once);
    }
    if let Some(time) = outgoing.time {
        request = request.timeout(time);
    }
    Ok(request)
}

/// A header that is never printed.
fn secret(text: &str) -> Result<HeaderValue, Problem> {
    let mut value =
        HeaderValue::from_str(text).map_err(|_| Problem::Invalid("A header couldn't be made"))?;
    value.set_sensitive(true);
    Ok(value)
}

fn kept_nonce(origin: &str) -> Option<String> {
    NONCES.get()?.lock().ok()?.get(origin).cloned()
}

/// Keeps the nonce a server sends, and says whether it refused the request for want of it.
fn wants_nonce(origin: &str, status: StatusCode, headers: &HeaderMap) -> bool {
    let nonce = headers
        .get(misty_core::auth::NONCE_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|nonce| {
            !nonce.is_empty()
                && nonce.len() <= LONGEST_NONCE
                && nonce.bytes().all(|byte| byte.is_ascii_graphic())
        });
    let Some(nonce) = nonce else { return false };
    let is_new = NONCES
        .get_or_init(Default::default)
        .lock()
        .is_ok_and(|mut held| {
            held.insert(origin.to_owned(), nonce.to_owned()).as_deref() != Some(nonce)
        });
    is_new
        && status == StatusCode::UNAUTHORIZED
        && headers
            .get_all(WWW_AUTHENTICATE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .any(misty_core::auth::wants_nonce)
}

/// Sends it, once more if the server first gives the nonce it wants. A read that found no server is
/// tried once more too, because a connection can die while the app is away.
pub async fn send(outgoing: &Outgoing) -> Result<Response, Problem> {
    let mut tries_left = if outgoing.method == Method::GET { 1 } else { 0 };
    let mut asked_for_nonce = false;
    loop {
        match prepared(outgoing)?.send().await {
            Ok(answer) => {
                let wanted = wants_nonce(&outgoing.origin, answer.status(), answer.headers());
                if !wanted || asked_for_nonce {
                    return Ok(answer);
                }
                asked_for_nonce = true;
            }
            Err(error) if tries_left > 0 && !error.is_timeout() => tries_left -= 1,
            Err(_) => return Err(Problem::Unreachable),
        }
    }
}

enum Kept {
    Nothing,
    Pair(Pair),
    Ended,
}

fn kept(headers: &HeaderMap) -> Kept {
    if headers.contains_key(SESSION_ENDED) {
        return Kept::Ended;
    }
    let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    match (text(ACCESS), text(REFRESH_TOKEN)) {
        (Some(access), Some(refresh)) => {
            Pair::checked(access, refresh).map_or(Kept::Nothing, Kept::Pair)
        }
        _ => Kept::Nothing,
    }
}

async fn read(answer: Response) -> Result<Answer, Problem> {
    let status = answer.status().as_u16();
    let retry_after = answer
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse().ok());
    let text = answer.text().await.map_err(|_| Problem::Unreachable)?;
    let body =
        serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text.trim().to_owned()));
    Ok(Answer {
        status,
        body,
        retry_after,
        ended: false,
        account: None,
    })
}

fn signed_out() -> Answer {
    Answer {
        status: 401,
        body: json!({ "code": "not_authenticated" }),
        retry_after: None,
        ended: true,
        account: None,
    }
}

/// Gets new tokens. Only one refresh runs at a time, because a server ends a session whose old refresh
/// token is used again. It runs to its end even if nobody waits for it any more, so its answer is kept.
async fn refresh(base: String, slot: String, used: String) -> Result<Option<Answer>, Problem> {
    tokio::spawn(async move {
        let _turn = REFRESHING.lock().await;
        match tokens::of(&slot)? {
            None => return Ok(Some(signed_out())),
            Some(pair) if pair.access != used => return Ok(None),
            Some(_) => {}
        }
        let (url, origin) = address(&base, "/auth/refresh")?;
        let outgoing = Outgoing {
            method: Method::POST,
            url,
            origin,
            slot: slot.clone(),
            body: None,
            extra_headers: Vec::new(),
            token: Token::Refresh,
            once: None,
            time: Some(REFRESH),
        };
        let answer = send(&outgoing).await?;
        let over = match kept(answer.headers()) {
            Kept::Pair(pair) => {
                let current = tokens::replace(&slot, pair, &used)?;
                return Ok((!current).then(signed_out));
            }
            Kept::Ended => true,
            // A challenge is about the proof, as when the phone's clock is wrong, and not about the session.
            Kept::Nothing => {
                answer.status() == StatusCode::UNAUTHORIZED
                    && !answer.headers().contains_key(WWW_AUTHENTICATE)
            }
        };
        let mut answer = read(answer).await?;
        if over {
            tokens::forget_used(&slot, &used)?;
        }
        answer.ended = over;
        if (200..300).contains(&answer.status) {
            answer.status = 502;
        }
        Ok(Some(answer))
    })
    .await
    .unwrap_or(Err(Problem::Aborted))
}

pub async fn request(ask: Ask) -> Result<Answer, Problem> {
    let (url, origin) = address(&ask.base, &ask.path)?;
    let slot = tokens::slot(&origin, &ask.account);
    let path = ask.path.split(['?', '#']).next().unwrap_or_default();
    let method = Method::from_bytes(ask.method.as_bytes())
        .map_err(|_| Problem::Invalid("That isn't a method"))?;
    let mut extra_headers: Vec<(String, String)> =
        ask.headers.unwrap_or_default().into_iter().collect();
    let custom_content_type = extra_headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.clone());
    extra_headers.retain(|(k, _)| !k.eq_ignore_ascii_case("content-type"));

    let body = match (&ask.body, &ask.bytes_base64, &ask.picture) {
        (Some(body), _, _) => Some((
            custom_content_type.unwrap_or_else(|| "application/json".to_owned()),
            body.to_string().into_bytes(),
        )),
        (None, Some(encoded), _) => {
            let bytes = BASE64_STANDARD
                .decode(encoded.trim())
                .map_err(|_| Problem::Invalid("Binary body couldn't be decoded"))?;
            Some((
                custom_content_type.unwrap_or_else(|| "application/octet-stream".to_owned()),
                bytes,
            ))
        }
        (None, None, Some(file)) => {
            let bytes = tokio::fs::read(file)
                .await
                .map_err(|_| Problem::Invalid("The picture couldn't be read"))?;
            Some(("image/png".to_owned(), bytes))
        }
        (None, None, None) => None,
    };
    // Signing in with Google is the one thing done both by nobody yet and by someone who is in.
    let proves = path.starts_with("/auth/google") && !ask.account.is_empty();
    let nobody = OPEN.contains(&path) || path == GOOGLE_DONE;
    let outgoing = Outgoing {
        method,
        url,
        origin: origin.clone(),
        slot: slot.clone(),
        body,
        extra_headers,
        token: if nobody && !proves {
            Token::Neither
        } else {
            Token::Access
        },
        once: ask.once,
        time: Some(ask.seconds.map_or(ANSWER, Duration::from_secs)),
    };
    if outgoing.token == Token::Neither {
        return open(outgoing, SIGNS_IN.contains(&path)).await;
    }
    let Some(mut pair) = tokens::of(&slot)? else {
        return Ok(signed_out());
    };
    if pair.nearly_over(keys::now()) {
        if let Some(refused) = refresh(ask.base.clone(), slot.clone(), pair.access.clone()).await? {
            return Ok(refused);
        }
        pair = match tokens::of(&slot)? {
            Some(pair) => pair,
            None => return Ok(signed_out()),
        };
    }
    let mut answer = send(&outgoing).await?;
    if answer.status() == StatusCode::UNAUTHORIZED {
        let challenged = answer.headers().contains_key(WWW_AUTHENTICATE);
        let refused = read(answer).await?;
        // A wrong password is a 401 too, and new tokens wouldn't change it.
        if !challenged && !is_signed_out(&refused.body) {
            return Ok(refused);
        }
        if let Some(refused) = refresh(ask.base.clone(), slot.clone(), pair.access).await? {
            return Ok(refused);
        }
        answer = send(&outgoing).await?;
    }
    if matches!(kept(answer.headers()), Kept::Ended) {
        tokens::forget(&slot)?;
        let mut answer = read(answer).await?;
        answer.ended = true;
        return Ok(answer);
    }
    let Some(file) = ask.save_to else {
        return read(answer).await;
    };
    if answer.status().is_redirection() {
        let link = answer
            .headers()
            .get(LOCATION)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        return fetch(&link, &file, outgoing.time).await;
    }
    if !answer.status().is_success() {
        return read(answer).await;
    }
    if answer
        .headers()
        .get(SIGNED_DOWNLOAD)
        .is_some_and(|value| value == "1")
    {
        let told = read(answer).await?;
        return fetch(
            told.body["url"].as_str().unwrap_or_default(),
            &file,
            outgoing.time,
        )
        .await;
    }
    save(answer, &file).await
}

/// Gets a file the server keeps elsewhere. The link is all it needs, so nothing about the account goes with it.
async fn fetch(link: &str, file: &str, time: Option<Duration>) -> Result<Answer, Problem> {
    const WRONG: Problem = Problem::Invalid("The server gave no link that can be used");
    let link = Url::parse(link).map_err(|_| WRONG)?;
    let local = matches!(link.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(link.scheme() == "https" || (link.scheme() == "http" && local)) {
        return Err(WRONG);
    }
    let mut request = client()?.get(link);
    if let Some(time) = time {
        request = request.timeout(time);
    }
    let answer = request.send().await.map_err(|_| Problem::Unreachable)?;
    if !answer.status().is_success() {
        let body = json!({ "message": "The file couldn't be downloaded. Try again." });
        return Ok(Answer {
            status: answer.status().as_u16().max(400),
            body,
            retry_after: None,
            ended: false,
            account: None,
        });
    }
    save(answer, file).await
}

fn parse_sse_events(buffer: &mut Vec<u8>) -> Vec<Value> {
    let mut events = Vec::new();
    while let Some(end) = buffer.windows(2).position(|pair| pair == b"\n\n") {
        let block: Vec<u8> = buffer.drain(..end + 2).collect();
        if let Ok(text) = std::str::from_utf8(&block) {
            let mut data = String::new();
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("data:") {
                    if !data.is_empty() {
                        data.push('\n');
                    }
                    data.push_str(rest.trim());
                }
            }
            if !data.is_empty() {
                if let Ok(parsed) = serde_json::from_str::<Value>(&data) {
                    events.push(parsed);
                }
            }
        }
    }
    events
}

/// The stream of what happens to the account. It is kept open between two reads, because each new one
/// starts by saying that everything may have changed.
struct Events {
    slot: String,
    answer: Response,
    arrived: Vec<u8>,
    heard: tokio::time::Instant,
}

static EVENTS: TurnMutex<Option<Events>> = TurnMutex::const_new(None);
/// The server says something at least every 25 seconds, so a stream that is silent for longer is gone.
const EVENTS_SILENCE: Duration = Duration::from_secs(60);

/// Opens the stream, or answers with nothing once nobody is signed in.
async fn open_events(base: &str, slot: &str) -> Result<Option<Events>, Problem> {
    let (url, origin) = address(base, "/me/events")?;
    let Some(mut pair) = tokens::of(slot)? else {
        return Ok(None);
    };
    if pair.nearly_over(keys::now()) {
        if let Some(refused) =
            refresh(base.to_owned(), slot.to_owned(), pair.access.clone()).await?
        {
            return if refused.ended {
                Ok(None)
            } else {
                Err(Problem::Unreachable)
            };
        }
        pair = match tokens::of(slot)? {
            Some(pair) => pair,
            None => return Ok(None),
        };
    }
    let outgoing = Outgoing {
        method: Method::GET,
        url,
        origin,
        slot: slot.to_owned(),
        body: None,
        extra_headers: vec![(ACCEPT.as_str().to_owned(), "text/event-stream".to_owned())],
        token: Token::Access,
        once: None,
        time: None,
    };
    let mut answer = send(&outgoing).await?;
    if answer.status() == StatusCode::UNAUTHORIZED {
        if let Some(refused) = refresh(base.to_owned(), slot.to_owned(), pair.access).await? {
            return if refused.ended {
                Ok(None)
            } else {
                Err(Problem::Unreachable)
            };
        }
        answer = send(&outgoing).await?;
    }
    if matches!(kept(answer.headers()), Kept::Ended) {
        tokens::forget(slot)?;
        return Ok(None);
    }
    if !answer.status().is_success() {
        return Err(Problem::Unreachable);
    }
    Ok(Some(Events {
        slot: slot.to_owned(),
        answer,
        arrived: Vec::new(),
        heard: tokio::time::Instant::now(),
    }))
}

/// Waits up to `seconds` for the next events of the account. An empty list means that nothing happened.
pub async fn poll_events(base: &str, account: &str, seconds: u64) -> Result<Value, Problem> {
    let slot = tokens::slot(&address(base, "/me/events")?.1, account);
    let ended = || json!({ "events": [], "ended": true });
    let mut held = EVENTS.lock().await;
    if tokens::of(&slot)?.is_none() {
        *held = None;
        return Ok(ended());
    }
    if held
        .as_ref()
        .is_some_and(|open| open.slot != slot || open.heard.elapsed() > EVENTS_SILENCE)
    {
        *held = None;
    }
    if held.is_none() {
        *held = open_events(base, &slot).await?;
    }
    let Some(open) = held.as_mut() else {
        return Ok(ended());
    };
    let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds.clamp(1, 60));
    loop {
        match tokio::time::timeout_at(deadline, open.answer.chunk()).await {
            Ok(Ok(Some(piece))) => {
                open.heard = tokio::time::Instant::now();
                open.arrived
                    .extend(piece.iter().copied().filter(|byte| *byte != b'\r'));
                let events = parse_sse_events(&mut open.arrived);
                if !events.is_empty() {
                    return Ok(json!({ "events": events, "ended": false }));
                }
                if open.arrived.len() <= MAX_EVENT_BUFFER {
                    continue;
                }
            }
            Err(_) => return Ok(json!({ "events": [], "ended": false })),
            Ok(Ok(None) | Err(_)) => {}
        }
        *held = None;
        return Err(Problem::Unreachable);
    }
}

fn is_signed_out(body: &Value) -> bool {
    body["code"] == "not_authenticated" || body.as_str() == Some("not authenticated")
}

/// Writes an answer to a file. A half one never takes the place of what was there.
async fn save(mut answer: Response, file: &str) -> Result<Answer, Problem> {
    const UNSAVED: Problem = Problem::Invalid("The file couldn't be saved");
    let status = answer.status().as_u16();
    let part = format!("{file}.part");
    let mut whole = std::fs::File::create(&part).map_err(|_| UNSAVED)?;
    let saved = loop {
        match answer.chunk().await {
            Ok(Some(piece)) if std::io::Write::write_all(&mut whole, &piece).is_err() => {
                break Err(UNSAVED)
            }
            Ok(Some(_)) => {}
            Ok(None) => break std::fs::rename(&part, file).map_err(|_| UNSAVED),
            Err(_) => break Err(Problem::Unreachable),
        }
    };
    if saved.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    saved?;
    Ok(Answer {
        status,
        body: Value::Null,
        retry_after: None,
        ended: false,
        account: None,
    })
}

async fn open(outgoing: Outgoing, signs_in: bool) -> Result<Answer, Problem> {
    let mut answer = send(&outgoing).await?;
    if signs_in && answer.status() == StatusCode::CONFLICT {
        let refused = read(answer).await?;
        // The server knows this phone's id with another key, as after the key was lost. The other accounts here are
        // known by that id too, so it only changes while there are none.
        if refused.body["code"] != "device_mismatch"
            || !tokens::none()?
            || device::renew().is_none()
        {
            return Ok(refused);
        }
        answer = send(&outgoing).await?;
    }
    let account = match kept(answer.headers()) {
        Kept::Pair(pair) if signs_in => Some(tokens::sign_in(&outgoing.origin, pair)?),
        _ => None,
    };
    let mut answer = read(answer).await?;
    answer.account = account;
    Ok(answer)
}

/// Ends the session at the server if it can be told soon, and forgets it here either way.
pub async fn sign_out(base: &str, account: &str) -> Result<(), Problem> {
    let (url, origin) = address(base, "/logout")?;
    let slot = tokens::slot(&origin, account);
    if tokens::of(&slot)?.is_some() {
        let outgoing = Outgoing {
            method: Method::POST,
            url,
            origin,
            slot: slot.clone(),
            body: None,
            extra_headers: Vec::new(),
            token: Token::Refresh,
            once: None,
            time: Some(SIGN_OUT),
        };
        let _ = tokio::time::timeout(SIGN_OUT, async {
            let _turn = REFRESHING.lock().await;
            send(&outgoing).await
        })
        .await;
    }
    tokens::forget(&slot)
}

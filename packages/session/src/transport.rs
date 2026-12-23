//! One request: what is sent with it, the token it needs, and what is kept from the answer.

use crate::{
    device, keys,
    tokens::{self, Pair},
    Problem,
};
use reqwest::{
    header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE, WWW_AUTHENTICATE},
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

const SESSION_ENDED: &str = "x-misty-session-ended";
const ACCESS: &str = "x-misty-access-token";
const REFRESH_TOKEN: &str = "x-misty-refresh-token";

/// What the app asks for. `path` is under the server's API, such as `/me`.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Ask {
    pub base: String,
    pub method: String,
    pub path: String,
    pub body: Option<Value>,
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
    pub body: Option<(&'static str, Vec<u8>)>,
    pub token: Token,
    pub once: Option<String>,
    /// None waits as long as the server keeps talking.
    pub time: Option<Duration>,
}

pub struct Answer {
    pub status: u16,
    pub body: Value,
    pub retry_after: Option<u64>,
    /// Nobody is signed in on this phone any more.
    pub ended: bool,
}

impl Answer {
    pub fn told(self) -> Value {
        json!({ "status": self.status, "body": self.body, "retryAfter": self.retry_after, "ended": self.ended })
    }
}

/// Asked for before anyone is signed in, so no token goes with them.
const OPEN: [&str; 7] = [
    "/health",
    "/login",
    "/register",
    "/auth/device",
    "/auth/second-factor",
    "/auth/forgot-password",
    "/auth/refresh",
];
/// The ones whose answer signs this phone in.
const SIGNS_IN: [&str; 3] = ["/login", "/register", "/auth/second-factor"];

static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static NONCES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static REFRESHING: TurnMutex<()> = TurnMutex::const_new(());

fn client() -> Result<&'static reqwest::Client, Problem> {
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    // The desktop's TLS uses *ring* too. Newer versions of rustls warn that it has no post-quantum keys.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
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
    let inside = url.path().starts_with(&format!("{}/", server.path().trim_end_matches('/')));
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
        .header("X-Misty-Platform", "ios")
        .header("X-Misty-App-Version", about.version)
        .header("X-Misty-Token-Transport", "bearer")
        .header("X-Misty-CSRF", "1");
    if let Some(id) = device::id() {
        request = request.header("X-Misty-Device", id);
        if !about.name.is_empty() {
            let name = percent_encoding::utf8_percent_encode(&about.name, percent_encoding::NON_ALPHANUMERIC);
            request = request.header("X-Misty-Device-Name", name.to_string());
        }
    }
    let pair = match outgoing.token {
        Token::Neither => None,
        Token::Access | Token::Refresh => tokens::of(&outgoing.origin)?,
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
    request = request.header(session::HEADER, secret(&proof)?);
    if let Some(credential) = credential {
        request = request.header(AUTHORIZATION, secret(&format!("{} {credential}", session::SCHEME))?);
    }
    if let Some((kind, body)) = &outgoing.body {
        request = request.header(CONTENT_TYPE, *kind).body(body.clone());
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
    let mut value = HeaderValue::from_str(text).map_err(|_| Problem::Invalid("A header couldn't be made"))?;
    value.set_sensitive(true);
    Ok(value)
}

fn kept_nonce(origin: &str) -> Option<String> {
    NONCES.get()?.lock().ok()?.get(origin).cloned()
}

/// Keeps the nonce a server sends, and says whether it refused the request for want of it.
fn wants_nonce(origin: &str, status: StatusCode, headers: &HeaderMap) -> bool {
    let nonce = headers
        .get(session::NONCE_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|nonce| {
            !nonce.is_empty() && nonce.len() <= LONGEST_NONCE && nonce.bytes().all(|byte| byte.is_ascii_graphic())
        });
    let Some(nonce) = nonce else { return false };
    let is_new = NONCES
        .get_or_init(Default::default)
        .lock()
        .is_ok_and(|mut held| held.insert(origin.to_owned(), nonce.to_owned()).as_deref() != Some(nonce));
    is_new
        && status == StatusCode::UNAUTHORIZED
        && headers
            .get_all(WWW_AUTHENTICATE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .any(session::wants_nonce)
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
        (Some(access), Some(refresh)) => Pair::checked(access, refresh).map_or(Kept::Nothing, Kept::Pair),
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
    let body = serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text.trim().to_owned()));
    Ok(Answer { status, body, retry_after, ended: false })
}

fn signed_out() -> Answer {
    Answer { status: 401, body: json!({ "code": "not_authenticated" }), retry_after: None, ended: true }
}

/// Gets new tokens. Only one refresh runs at a time, because a server ends a session whose old refresh
/// token is used again. It runs to its end even if nobody waits for it any more, so its answer is kept.
async fn refresh(base: String, origin: String, used: String) -> Result<Option<Answer>, Problem> {
    tokio::spawn(async move {
        let _turn = REFRESHING.lock().await;
        let since = tokens::changes()?;
        match tokens::of(&origin)? {
            None => return Ok(Some(signed_out())),
            Some(pair) if pair.access != used => return Ok(None),
            Some(_) => {}
        }
        let outgoing = Outgoing {
            method: Method::POST,
            url: address(&base, "/auth/refresh")?.0,
            origin: origin.clone(),
            body: None,
            token: Token::Refresh,
            once: None,
            time: Some(REFRESH),
        };
        let answer = send(&outgoing).await?;
        let over = match kept(answer.headers()) {
            Kept::Pair(pair) => {
                let current = tokens::replace(&origin, pair, since)?;
                return Ok((!current).then(signed_out));
            }
            Kept::Ended => true,
            // A challenge is about the proof, as when the phone's clock is wrong, and not about the session.
            Kept::Nothing => {
                answer.status() == StatusCode::UNAUTHORIZED && !answer.headers().contains_key(WWW_AUTHENTICATE)
            }
        };
        let mut answer = read(answer).await?;
        if over && tokens::changes()? == since {
            tokens::forget(&origin)?;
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
    let path = ask.path.split(['?', '#']).next().unwrap_or_default();
    let method = Method::from_bytes(ask.method.as_bytes()).map_err(|_| Problem::Invalid("That isn't a method"))?;
    let body = match (&ask.body, &ask.picture) {
        (Some(body), _) => Some(("application/json", body.to_string().into_bytes())),
        (None, Some(file)) => {
            let bytes = tokio::fs::read(file).await.map_err(|_| Problem::Invalid("The picture couldn't be read"))?;
            Some(("image/png", bytes))
        }
        (None, None) => None,
    };
    let outgoing = Outgoing {
        method,
        url,
        origin: origin.clone(),
        body,
        token: if OPEN.contains(&path) { Token::Neither } else { Token::Access },
        once: ask.once,
        time: Some(ask.seconds.map_or(ANSWER, Duration::from_secs)),
    };
    if outgoing.token == Token::Neither {
        return open(outgoing, SIGNS_IN.contains(&path)).await;
    }
    let Some(mut pair) = tokens::of(&origin)? else {
        return Ok(signed_out());
    };
    if pair.nearly_over(keys::now()) {
        if let Some(refused) = refresh(ask.base.clone(), origin.clone(), pair.access.clone()).await? {
            return Ok(refused);
        }
        pair = match tokens::of(&origin)? {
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
        if let Some(refused) = refresh(ask.base.clone(), origin.clone(), pair.access).await? {
            return Ok(refused);
        }
        answer = send(&outgoing).await?;
    }
    if matches!(kept(answer.headers()), Kept::Ended) {
        tokens::forget(&origin)?;
        let mut answer = read(answer).await?;
        answer.ended = true;
        return Ok(answer);
    }
    match ask.save_to {
        Some(file) if answer.status().is_success() => save(answer, &file).await,
        _ => read(answer).await,
    }
}

fn is_signed_out(body: &Value) -> bool {
    body["code"] == "not_authenticated" || body.as_str() == Some("not authenticated")
}

async fn save(answer: Response, file: &str) -> Result<Answer, Problem> {
    let status = answer.status().as_u16();
    let bytes = answer.bytes().await.map_err(|_| Problem::Unreachable)?;
    tokio::fs::write(file, &bytes).await.map_err(|_| Problem::Invalid("The file couldn't be saved"))?;
    Ok(Answer { status, body: Value::Null, retry_after: None, ended: false })
}

async fn open(outgoing: Outgoing, signs_in: bool) -> Result<Answer, Problem> {
    let mut answer = send(&outgoing).await?;
    if signs_in && answer.status() == StatusCode::CONFLICT {
        let refused = read(answer).await?;
        // The server knows this phone's id with another key, as after the key was lost.
        if refused.body["code"] != "device_mismatch" || device::renew().is_none() {
            return Ok(refused);
        }
        answer = send(&outgoing).await?;
    }
    if signs_in {
        if let Kept::Pair(pair) = kept(answer.headers()) {
            tokens::sign_in(&outgoing.origin, pair)?;
        }
    }
    read(answer).await
}

/// Ends the session at the server if it can be told soon, and forgets it here either way.
pub async fn sign_out(base: &str) -> Result<(), Problem> {
    let (url, origin) = address(base, "/logout")?;
    if tokens::of(&origin)?.is_some() {
        let outgoing = Outgoing {
            method: Method::POST,
            url,
            origin: origin.clone(),
            body: None,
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
    tokens::forget(&origin)
}

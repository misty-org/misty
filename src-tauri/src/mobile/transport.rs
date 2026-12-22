use super::*;

pub(super) const LOGIN_PATHS: [&str; 6] = [
    "/login",
    "/register",
    "/auth/google/complete",
    "/auth/confirm-email/sign-in",
    "/auth/second-factor",
    "/auth/device",
];

pub(super) fn body_from_json(value: &Value) -> Result<Vec<u8>, String> {
    let byte = |item: &Value| item.as_u64().and_then(|b| u8::try_from(b).ok());
    let bytes: Option<Vec<u8>> = match value {
        Value::Null => Some(Vec::new()),
        Value::Array(items) => items.iter().map(byte).collect(),
        Value::Object(fields) => (0..fields.len())
            .map(|i| fields.get(&i.to_string()).and_then(byte))
            .collect(),
        _ => None,
    };
    bytes.ok_or_else(|| "Expected binary request body".to_owned())
}

pub(super) fn renderer_may_set(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "cookie"
            | "authorization"
            | "origin"
            | "host"
            | "content-length"
            | "connection"
            | "user-agent"
            | "x-misty-token-transport"
            | "x-misty-access-token"
            | "x-misty-refresh-token"
            | "x-misty-session-ended"
            | "x-misty-models"
            | "x-misty-app-version"
            | "x-misty-device"
            | "x-misty-platform"
            | "dpop"
            | "dpop-nonce"
    )
}

pub(super) fn renderer_headers(headers: &reqwest::header::HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(name, value)| {
            let lower = name.as_str().to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "set-cookie"
                    | "dpop-nonce"
                    | "x-misty-access-token"
                    | "x-misty-refresh-token"
                    | "x-misty-session-ended"
            ) {
                return None;
            }
            Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Token {
    Access,
    Refresh,
    Neither,
}

pub(super) enum Captured {
    Nothing,
    Signed,
    Ended,
}

#[derive(Clone)]
pub(super) struct Outgoing {
    pub(super) method: reqwest::Method,
    pub(super) url: url::Url,
    pub(super) origin: String,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: Option<Vec<u8>>,
    pub(super) token: Token,
}

pub(super) const MOST_NONCE: usize = 64;
pub(super) const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
pub(super) const READ_TIMEOUT: Duration = Duration::from_secs(90);
pub(super) const REFRESH_TIMEOUT: Duration = Duration::from_secs(15);
pub(super) const MOST_LOCAL_ANSWER: usize = 64 << 10;
pub(super) const UNRESERVED: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub(super) static NONCES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
pub(super) static REFRESHING: OnceLock<AsyncMutex<()>> = OnceLock::new();

pub(super) fn platform() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else {
        "ios"
    }
}

pub(super) fn kept_nonce(origin: &str) -> Option<String> {
    NONCES.get()?.lock().ok()?.get(origin).cloned()
}

pub(super) fn heard(origin: &str, status: u16, headers: &reqwest::header::HeaderMap) -> bool {
    let Some(nonce) = headers
        .get(session::NONCE_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|nonce| {
            !nonce.is_empty()
                && nonce.len() <= MOST_NONCE
                && nonce.bytes().all(|byte| byte.is_ascii_graphic())
        })
    else {
        return false;
    };
    let fresh = match NONCES.get_or_init(Default::default).lock() {
        Ok(mut held) => held.insert(origin.to_owned(), nonce.to_owned()).as_deref() != Some(nonce),
        Err(_) => false,
    };
    fresh
        && status == 401
        && headers
            .get_all(reqwest::header::WWW_AUTHENTICATE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .any(session::wants_nonce)
}

pub(super) fn access_token(origin: &str) -> Option<String> {
    sessions().lock().ok()?.tokens.get(origin)?.access.clone()
}

pub(super) fn has_refresh(origin: &str) -> bool {
    sessions().lock().is_ok_and(|store| {
        store
            .tokens
            .get(origin)
            .is_some_and(|t| t.refresh.is_some())
    })
}

pub(super) fn drop_tokens(origin: &str) {
    if let Ok(mut store) = sessions().lock() {
        if store.tokens.remove(origin).is_some() {
            store.save_secret(Secret::Tokens);
        }
    }
}

pub(super) fn credentials(
    origin: &str,
    token: Token,
) -> Result<(Option<String>, Option<String>), String> {
    let store = sessions().lock().map_err(|_| "Session store unavailable")?;
    let held = store.tokens.get(origin);
    Ok(match token {
        Token::Access => {
            let access = held.and_then(|t| t.access.clone());
            (access.clone(), access)
        }
        Token::Refresh => (held.and_then(|t| t.refresh.clone()), None),
        Token::Neither => (None, None),
    })
}

pub(super) fn prepared(outgoing: &Outgoing) -> Result<reqwest::RequestBuilder, String> {
    let mut builder = http_client().request(outgoing.method.clone(), outgoing.url.clone());
    let mut named = false;
    for (name, value) in &outgoing.headers {
        if renderer_may_set(name) {
            named |= name.eq_ignore_ascii_case("x-misty-device-name");
            builder = builder.header(name, value);
        }
    }
    if let Some(id) = device::id() {
        builder = builder.header("X-Misty-Device", id);
        if !named {
            let name =
                percent_encoding::utf8_percent_encode(&device::name(), UNRESERVED).to_string();
            builder = builder.header("X-Misty-Device-Name", name);
        }
    }
    builder = builder
        .header("X-Misty-Platform", platform())
        .header("x-misty-token-transport", "bearer")
        .header("X-Misty-CSRF", "1")
        .header("X-Misty-App-Version", env!("CARGO_PKG_VERSION"));
    let (credential, access) = credentials(&outgoing.origin, outgoing.token)?;
    let nonce = kept_nonce(&outgoing.origin);
    builder = builder.header(
        session::HEADER,
        device_key::proof(
            &outgoing.origin,
            &outgoing.method,
            &outgoing.url,
            access.as_deref(),
            nonce.as_deref(),
        )?,
    );
    if let Some(credential) = credential {
        let mut value =
            reqwest::header::HeaderValue::from_str(&format!("{} {credential}", session::SCHEME))
                .map_err(|_| "Invalid session token")?;
        value.set_sensitive(true);
        builder = builder.header(reqwest::header::AUTHORIZATION, value);
    }
    if let Some(body) = &outgoing.body {
        builder = builder.body(body.clone());
    }
    if outgoing.token == Token::Refresh {
        builder = builder.timeout(REFRESH_TIMEOUT);
    }
    Ok(builder)
}

pub(super) async fn aborted(cancel: Option<&Notify>) {
    match cancel {
        Some(cancel) => cancel.notified().await,
        None => std::future::pending().await,
    }
}

pub(super) async fn send(
    outgoing: &Outgoing,
    cancel: Option<&Notify>,
) -> Result<reqwest::Response, String> {
    let mut response = tokio::select! {
        res = prepared(outgoing)?.send() => res.map_err(|e| format!("Could not reach the Misty server: {e}"))?,
        _ = aborted(cancel) => return Err("Request aborted".to_owned()),
    };
    if heard(
        &outgoing.origin,
        response.status().as_u16(),
        response.headers(),
    ) {
        response = tokio::select! {
            res = prepared(outgoing)?.send() => res.map_err(|e| format!("Could not reach the Misty server: {e}"))?,
            _ = aborted(cancel) => return Err("Request aborted".to_owned()),
        };
        heard(
            &outgoing.origin,
            response.status().as_u16(),
            response.headers(),
        );
    }
    Ok(response)
}

pub(super) fn subject(token: &str, kind: &str) -> Option<String> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    if token.len() > 4096 {
        return None;
    }
    let mut parts = token.split('.');
    let (Some(_), Some(payload), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()?;
    if claims["token_use"].as_str() != Some(kind) {
        return None;
    }
    claims["sub"]
        .as_str()
        .filter(|sub| !sub.is_empty())
        .map(str::to_owned)
}

pub(super) fn paired(access: &str, refresh: &str) -> bool {
    matches!(
        (subject(access, "access"), subject(refresh, "refresh")),
        (Some(a), Some(r)) if a == r
    )
}

pub(super) fn capture(origin: &str, headers: &reqwest::header::HeaderMap) -> Captured {
    let token = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    if headers.contains_key("x-misty-session-ended") {
        drop_tokens(origin);
        return Captured::Ended;
    }
    let (Some(access), Some(refresh)) = (
        token("x-misty-access-token"),
        token("x-misty-refresh-token"),
    ) else {
        return Captured::Nothing;
    };
    if !capture_pair(origin, &access, &refresh) {
        return Captured::Nothing;
    }
    Captured::Signed
}

pub(super) fn capture_pair(origin: &str, access: &str, refresh: &str) -> bool {
    if !paired(access, refresh) {
        eprintln!("misty: the server sent session tokens that don't belong together");
        return false;
    }
    if let Ok(mut store) = sessions().lock() {
        store.tokens.insert(
            origin.to_owned(),
            StoredTokens {
                access: Some(access.to_owned()),
                refresh: Some(refresh.to_owned()),
            },
        );
        store.save_secret(Secret::Tokens);
    }
    true
}

pub(super) fn filter_device_wait_chunk(origin: &str, bytes: Vec<u8>) -> Vec<u8> {
    let Ok(text) = String::from_utf8(bytes.clone()) else {
        return bytes;
    };
    if !text.contains("event: approved") {
        return bytes;
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix("data:") {
            if let Ok(mut payload) =
                serde_json::from_str::<serde_json::Map<String, Value>>(rest.trim())
            {
                let access = payload
                    .remove("access_token")
                    .and_then(|v| v.as_str().map(str::to_owned));
                let refresh = payload
                    .remove("refresh_token")
                    .and_then(|v| v.as_str().map(str::to_owned));
                if let (Some(a), Some(r)) = (access, refresh) {
                    capture_pair(origin, &a, &r);
                }
                if let Ok(sanitized) = serde_json::to_string(&payload) {
                    out.push_str("data: ");
                    out.push_str(&sanitized);
                    if line.ends_with('\n') {
                        out.push('\n');
                    }
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    out.into_bytes()
}

pub(super) async fn read_limited(mut response: reqwest::Response) -> Vec<u8> {
    let mut bytes = Vec::new();
    while let Ok(Some(chunk)) = response.chunk().await {
        if bytes.len() + chunk.len() > MOST_LOCAL_ANSWER {
            break;
        }
        bytes.extend_from_slice(&chunk);
    }
    bytes
}

pub(super) async fn refresh(
    outgoing: &Outgoing,
    slot: &RequestSlot,
    used_access: Option<String>,
) -> Result<(u16, Option<Vec<u8>>), String> {
    let rotation = tauri::async_runtime::spawn(rotate(outgoing.clone(), used_access));
    tokio::select! {
        done = rotation => done.map_err(|_| "Could not refresh the Misty session".to_owned())?,
        _ = slot.cancel.notified() => Err("Request aborted".to_owned()),
    }
}

pub(super) async fn rotate(
    outgoing: Outgoing,
    used_access: Option<String>,
) -> Result<(u16, Option<Vec<u8>>), String> {
    let _turn = REFRESHING.get_or_init(|| AsyncMutex::new(())).lock().await;
    let current = access_token(&outgoing.origin);
    if current.is_some() && current != used_access {
        return Ok((204, None));
    }
    if !has_refresh(&outgoing.origin) {
        drop_tokens(&outgoing.origin);
        return Ok((401, Some(br#"{"code":"not_authenticated"}"#.to_vec())));
    }
    let response = send(&outgoing, None).await?;
    let status = response.status().as_u16();
    let status = match capture(&outgoing.origin, response.headers()) {
        Captured::Signed => return Ok((204, None)),
        Captured::Ended => status,
        Captured::Nothing if status == 401 => {
            drop_tokens(&outgoing.origin);
            status
        }
        Captured::Nothing if (200..300).contains(&status) => 502,
        Captured::Nothing => status,
    };
    Ok((status, Some(read_limited(response).await)))
}

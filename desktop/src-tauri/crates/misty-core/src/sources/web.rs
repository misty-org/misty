//! The one web client every place on the internet is reached through. It follows redirects only to
//! https (or to this computer, for tests), waits a bounded time for a server that says nothing, and
//! turns what went wrong into plain sentences: an address, a token or a server's own words never
//! end up in an error, a log or the page.
use std::{sync::OnceLock, time::Duration};

use futures_util::StreamExt;
use opendal::{
    raw::{HttpBody, HttpFetch},
    Buffer,
};
use reqwest::{redirect, Client, ClientBuilder, RequestBuilder, Response, StatusCode, Url};
use serde::de::DeserializeOwned;

use crate::sources::{SourceError, SourceResult};

const CONNECT_WAIT: Duration = Duration::from_secs(20);
const QUIET_WAIT: Duration = Duration::from_secs(60);
pub const LONGEST_QUIET: Duration = Duration::from_secs(10 * 60);
const LONGEST_PAUSE: Duration = Duration::from_secs(20);
const TRIES: u32 = 4;
const MOST_JSON: usize = 32 * 1024 * 1024;

type Tuner = fn(ClientBuilder) -> ClientBuilder;

static TUNER: OnceLock<Tuner> = OnceLock::new();

/// Lets the app add its network settings (its proxy) to the client. Called once, at launch.
pub fn set_tuner(tune: Tuner) {
    let _ = TUNER.set(tune);
}

fn this_computer(url: &Url) -> bool {
    url.host_str().is_some_and(|host| {
        host == "localhost"
            || host
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback())
    })
}

/// Endings of names that only a network of one's own hands out.
const LOCAL_ENDINGS: [&str; 6] = [
    ".local",
    ".localhost",
    ".lan",
    ".home",
    ".internal",
    ".home.arpa",
];

/// Whether an address is on this computer or the network it is in, as far as the address says.
fn nearby(url: &Url) -> bool {
    use std::net::IpAddr;
    let Some(host) = url.host_str() else {
        return false;
    };
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(address) => match address.to_canonical() {
            IpAddr::V4(own) => own.is_loopback() || own.is_private() || own.is_link_local(),
            IpAddr::V6(own) => {
                let first = own.segments()[0];
                own.is_loopback() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
            }
        },
        Err(_) => {
            let host = host.trim_end_matches('.').to_ascii_lowercase();
            !host.contains('.') || LOCAL_ENDINGS.iter().any(|end| host.ends_with(end))
        }
    }
}

/// Refuses an address files would cross the internet to unencrypted. A server on the person's own
/// network often has no certificate, so plain http is fine there.
pub(crate) fn encrypted_or_nearby(address: &str) -> SourceResult<()> {
    // Without a scheme, OpenDAL uses https.
    if !address.contains("://") {
        return Ok(());
    }
    let url = Url::parse(address)
        .map_err(|_| SourceError::Invalid("That isn't a web address.".into()))?;
    match url.scheme() {
        "https" => Ok(()),
        "http" if nearby(&url) => Ok(()),
        "http" => Err(SourceError::Invalid(
            "That address isn't encrypted, so anyone on the way could read your files. Use one that starts with https."
                .into(),
        )),
        _ => Err(SourceError::Invalid("That isn't a web address.".into())),
    }
}

/// Whether a request may carry a secret to `url`: over https, or to this computer.
pub(crate) fn private(url: &Url) -> bool {
    url.scheme() == "https" || (url.scheme() == "http" && this_computer(url))
}

fn follow(attempt: redirect::Attempt<'_>) -> redirect::Action {
    // A plain http address the person typed may redirect on the same host.
    let same_host = attempt
        .previous()
        .first()
        .is_some_and(|first| first.scheme() == "http" && first.host() == attempt.url().host());
    if attempt.previous().len() > 5 || !(private(attempt.url()) || same_host) {
        attempt.stop()
    } else {
        attempt.follow()
    }
}

pub fn client() -> SourceResult<Client> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    kept_client(&CLIENT, QUIET_WAIT)
}

/// The same for a request a service answers only once something happens, up to ten minutes later.
/// What is sent with it says for itself how long it may take.
pub fn patient_client() -> SourceResult<Client> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    kept_client(&CLIENT, LONGEST_QUIET)
}

fn kept_client(kept: &OnceLock<Client>, quiet: Duration) -> SourceResult<Client> {
    if let Some(client) = kept.get() {
        return Ok(client.clone());
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let builder = Client::builder()
        .user_agent("Misty")
        .connect_timeout(CONNECT_WAIT)
        .read_timeout(quiet)
        .redirect(redirect::Policy::custom(follow));
    let client = match TUNER.get() {
        Some(tune) => tune(builder),
        None => builder,
    }
    .build()
    .map_err(|_| SourceError::Cloud("Misty's web client couldn't start.".into()))?;
    Ok(kept.get_or_init(|| client).clone())
}

pub(crate) fn failed(error: reqwest::Error) -> SourceError {
    if error.is_timeout() {
        SourceError::Offline("The storage didn't answer in time.".into())
    } else if error.is_connect() {
        SourceError::Offline("The storage can't be reached. Check the internet connection.".into())
    } else if error.is_builder() {
        SourceError::Invalid("That isn't a web address.".into())
    } else {
        SourceError::Offline("The connection to the storage was lost.".into())
    }
}

/// What a refusal says, for the answers every service gives the same way.
pub(crate) fn status_error(status: StatusCode) -> SourceError {
    match status {
        StatusCode::UNAUTHORIZED => SourceError::SignedOut,
        StatusCode::FORBIDDEN => SourceError::Refused,
        StatusCode::NOT_FOUND | StatusCode::GONE => SourceError::Missing,
        StatusCode::PRECONDITION_FAILED => SourceError::Changed,
        StatusCode::TOO_MANY_REQUESTS => {
            SourceError::Cloud("The storage is busy. Try again shortly.".into())
        }
        StatusCode::INSUFFICIENT_STORAGE => SourceError::Full,
        other => SourceError::Cloud(format!(
            "The storage answered with an error (status: {}).",
            other.as_u16()
        )),
    }
}

fn pause(response: Option<&Response>, tried: u32) -> Duration {
    response
        .and_then(|response| response.headers().get(reqwest::header::RETRY_AFTER))
        .and_then(|value| value.to_str().ok()?.parse::<u64>().ok())
        .map(Duration::from_secs)
        .unwrap_or_else(|| Duration::from_millis(500 << tried))
        .min(LONGEST_PAUSE)
}

/// Google says 403 when an account may not have something, when it asks too often and when it is
/// full. The last two are given the statuses every other service uses for them.
async fn told_apart(response: Response) -> SourceResult<Response> {
    if response.status() != StatusCode::FORBIDDEN {
        return Ok(response);
    }
    let answer = http::Response::from(response);
    let (mut parts, body) = answer.into_parts();
    let body = whole(http::Response::new(body).into(), MOST_JSON).await?;
    let said: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    let reasons = said["error"]["errors"].as_array().into_iter().flatten();
    for reason in reasons.filter_map(|error| error["reason"].as_str()) {
        match reason {
            "userRateLimitExceeded" | "rateLimitExceeded" | "dailyLimitExceeded" => {
                parts.status = StatusCode::TOO_MANY_REQUESTS;
            }
            "storageQuotaExceeded" => parts.status = StatusCode::INSUFFICIENT_STORAGE,
            _ => {}
        }
    }
    Ok(http::Response::from_parts(parts, body).into())
}

/// Sends what `build` makes, again a few times when the service asks to wait. `repeats` says the
/// request changes nothing or can be made twice, so a lost connection is worth another try too.
pub(crate) async fn send(
    repeats: bool,
    build: impl Fn() -> RequestBuilder,
) -> SourceResult<Response> {
    let mut tried = 0;
    loop {
        let answer = match build().send().await {
            Ok(response) => Ok(told_apart(response).await?),
            Err(error) => Err(error),
        };
        tried += 1;
        let wait = match &answer {
            Ok(response) => {
                let status = response.status();
                let busy = status == StatusCode::TOO_MANY_REQUESTS
                    || status == StatusCode::SERVICE_UNAVAILABLE;
                let stumbled = repeats
                    && matches!(
                        status,
                        StatusCode::BAD_GATEWAY | StatusCode::GATEWAY_TIMEOUT
                    );
                (busy || stumbled).then(|| pause(Some(response), tried))
            }
            Err(error) => {
                (repeats && !error.is_connect() && !error.is_builder()).then(|| pause(None, tried))
            }
        };
        match wait {
            Some(wait) if tried < TRIES => tokio::time::sleep(wait).await,
            _ => return answer.map_err(failed),
        }
    }
}

pub(crate) async fn whole(response: Response, most: usize) -> SourceResult<Vec<u8>> {
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(failed)?;
        if bytes.len() + chunk.len() > most {
            return Err(SourceError::Cloud(
                "The storage sent more than it was asked for.".into(),
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(crate) async fn json<T: DeserializeOwned>(response: Response) -> SourceResult<T> {
    serde_json::from_slice(&whole(response, MOST_JSON).await?)
        .map_err(|_| SourceError::Cloud("The storage's answer couldn't be read.".into()))
}

/// Marks an error that came from the connection rather than the service, so it can be told apart
/// once it has passed through OpenDAL.
#[derive(Debug)]
struct Away(SourceError);

impl std::fmt::Display for Away {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Away {}

fn away(error: reqwest::Error) -> opendal::Error {
    opendal::Error::new(opendal::ErrorKind::Unexpected, "the connection failed")
        .set_source(Away(failed(error)))
}

/// Misty's client, for OpenDAL's services.
pub(crate) struct Fetcher(Client);

impl Fetcher {
    pub(crate) fn new() -> SourceResult<Self> {
        client().map(Self)
    }
}

impl HttpFetch for Fetcher {
    async fn fetch(
        &self,
        request: http::Request<Buffer>,
    ) -> opendal::Result<http::Response<HttpBody>> {
        let (parts, body) = request.into_parts();
        let address = parts.uri.to_string();
        let url = Url::parse(&address).map_err(|_| {
            opendal::Error::new(
                opendal::ErrorKind::ConfigInvalid,
                "That isn't a web address.",
            )
        })?;
        let head = parts.method == http::Method::HEAD;
        // S3 takes the condition on the request that completes an upload in parts, where OpenDAL
        // leaves it out.
        let completes = parts.method == http::Method::POST
            && url.query_pairs().any(|(key, _)| key == "uploadId");
        let mut sending = self.0.request(parts.method, url).headers(parts.headers);
        if completes {
            sending = sending.header(http::header::IF_NONE_MATCH, "*");
        }
        if !body.is_empty() {
            sending = sending.body(body.to_bytes());
        }
        let mut response = sending.send().await.map_err(away)?;
        let length = (!head).then(|| response.content_length()).flatten();
        let mut answer = http::Response::builder()
            .status(response.status())
            .extension(parts.uri);
        if let Some(headers) = answer.headers_mut() {
            std::mem::swap(headers, response.headers_mut());
        }
        let stream = response.bytes_stream().map(|chunk| match chunk {
            Ok(bytes) => Ok(Buffer::from(bytes)),
            Err(error) => Err(away(error)),
        });
        answer
            .body(HttpBody::new(stream, length))
            .map_err(|_| opendal::Error::new(opendal::ErrorKind::Unexpected, "no answer"))
    }
}

/// OpenDAL's errors carry addresses and the service's own words, so only their kind is kept.
pub(crate) fn dal_error(error: opendal::Error) -> SourceError {
    use opendal::ErrorKind;
    if let Some(Away(why)) = std::error::Error::source(&error).and_then(|e| e.downcast_ref()) {
        return why.clone();
    }
    match error.kind() {
        ErrorKind::NotFound => SourceError::Missing,
        ErrorKind::PermissionDenied => SourceError::Refused,
        ErrorKind::ConditionNotMatch | ErrorKind::AlreadyExists => SourceError::Changed,
        ErrorKind::RateLimited => {
            SourceError::Cloud("The storage is busy. Try again shortly.".into())
        }
        ErrorKind::ConfigInvalid => {
            SourceError::Invalid("The storage's address or options can't be used.".into())
        }
        ErrorKind::Unsupported => SourceError::Cloud("The storage can't do that.".into()),
        _ => {
            let text = error.to_string();
            let status = text
                .split("status: ")
                .nth(1)
                .and_then(|rest| rest.get(..3)?.parse::<u16>().ok())
                .and_then(|status| StatusCode::from_u16(status).ok());
            match status {
                Some(status) => status_error(status),
                None => SourceError::Cloud("The storage's answer couldn't be read.".into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_travels_only_over_https_or_to_this_computer() {
        for yes in [
            "https://a.example/x",
            "http://127.0.0.1:9",
            "http://[::1]:9",
            "http://localhost",
        ] {
            assert!(private(&Url::parse(yes).unwrap()), "{yes}");
        }
        for no in [
            "http://a.example/x",
            "ftp://a.example",
            "http://localhost.example",
        ] {
            assert!(!private(&Url::parse(no).unwrap()), "{no}");
        }
    }

    #[test]
    fn plain_http_is_only_for_a_server_nearby() {
        for yes in [
            "https://s3.example.com",
            "s3.example.com",
            "http://127.0.0.1:9000",
            "http://192.168.1.20:9000",
            "http://10.0.0.4",
            "http://172.16.3.1",
            "http://[fd12::1]:9000",
            "http://[fe80::1]",
            "http://nas:9000",
            "http://NAS.local",
            "http://minio.home.arpa",
        ] {
            assert!(encrypted_or_nearby(yes).is_ok(), "{yes}");
        }
        for no in [
            "http://s3.example.com",
            "http://8.8.8.8:9000",
            "http://172.32.0.1",
            "http://[2001:db8::1]",
            "http://local.example.com",
            "http://nas.local.example.com",
            "ftp://nas",
        ] {
            assert!(encrypted_or_nearby(no).is_err(), "{no}");
        }
    }

    #[tokio::test]
    async fn a_full_drive_is_told_from_one_that_refuses() {
        let answer = |reason: &str| {
            let body = format!(r#"{{"error":{{"errors":[{{"reason":"{reason}"}}]}}}}"#);
            let answer = http::Response::builder().status(403).body(body).unwrap();
            async move { status_error(told_apart(answer.into()).await.unwrap().status()) }
        };
        let full = answer("storageQuotaExceeded").await;
        assert!(matches!(full, SourceError::Full), "{full}");
        let shut = answer("insufficientFilePermissions").await;
        assert!(matches!(shut, SourceError::Refused), "{shut}");
        let busy = answer("rateLimitExceeded").await;
        assert!(busy.to_string().contains("busy"), "{busy}");
    }

    #[test]
    fn a_patient_client_outlasts_a_service_that_waits_for_news() {
        let patient = format!("{:?}", patient_client().unwrap());
        assert!(patient.contains("read_timeout: 600s"), "{patient}");
        let usual = format!("{:?}", client().unwrap());
        assert!(usual.contains("read_timeout: 60s"), "{usual}");
    }

    #[test]
    fn an_opendal_error_keeps_no_address_and_no_words_of_the_service() {
        let error = opendal::Error::new(opendal::ErrorKind::Unexpected, "secret words")
            .with_context("url", "https://host/?token=abc")
            .with_context("response", "Parts { status: 500, version: HTTP/1.1 }");
        assert_eq!(
            dal_error(error).to_string(),
            "The storage answered with an error (status: 500)."
        );
    }
}

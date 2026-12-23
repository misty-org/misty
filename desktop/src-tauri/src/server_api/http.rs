use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_LENGTH, CONTENT_TYPE};
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::account::session::{self, Captured, Token};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ANSWER: usize = 16 * 1024 * 1024;
const CHUNK: usize = 1024 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct ServerError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl ServerError {
    pub(super) fn new(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.to_owned(),
            message: message.into(),
        }
    }

    fn offline() -> Self {
        Self::new(0, "offline", "Misty couldn't reach your Misty server.")
    }

    fn signed_out() -> Self {
        Self::new(
            401,
            "signed_out",
            "Sign in to Misty again to reach your Spaces.",
        )
    }

    pub(super) fn of_answer(status: u16, body: &[u8]) -> Self {
        let parsed: Option<Value> = serde_json::from_slice(body).ok();
        let code = parsed
            .as_ref()
            .and_then(|value| value["error"].as_str().or_else(|| value["code"].as_str()))
            .unwrap_or("")
            .to_owned();
        let message = match (status, code.as_str()) {
            (413, "storage_limit") => "This Space has no room left for that.".to_owned(),
            (404, _) => "That isn't on the server any more.".to_owned(),
            (403, _) => "You can't do that in this Space.".to_owned(),
            _ => parsed
                .as_ref()
                .and_then(|value| value["message"].as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("The server answered {status}.")),
        };
        Self {
            status,
            code,
            message,
        }
    }
}

impl std::fmt::Display for ServerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl From<ServerError> for String {
    fn from(error: ServerError) -> Self {
        error.message
    }
}

pub(crate) struct Answer {
    pub status: u16,
    pub location: Option<String>,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

/// What a request carries. Bytes are cheap to send again after a new nonce or token.
#[derive(Clone)]
pub(super) enum Sent {
    Nothing,
    Json(Value),
    Bytes(bytes::Bytes),
}

impl From<Option<Value>> for Sent {
    fn from(body: Option<Value>) -> Self {
        body.map_or(Self::Nothing, Self::Json)
    }
}

#[derive(Clone)]
pub(crate) struct Server {
    base: url::Url,
    account: String,
    transfer: reqwest::Client,
}

impl Server {
    pub(crate) fn new(base: url::Url, account: String) -> Result<Self, String> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let transfer = crate::config::proxy::apply_to_client(
            reqwest::Client::builder()
                .user_agent(concat!("Misty/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(CONNECT_TIMEOUT),
        )
        .build()
        .map_err(|error| error.to_string())?;
        Ok(Self {
            base,
            account,
            transfer,
        })
    }

    fn url(&self, path: &str) -> Result<url::Url, ServerError> {
        let joined = format!("{}{}", self.base.as_str().trim_end_matches('/'), path);
        url::Url::parse(&joined).map_err(|_| ServerError::new(0, "bad_path", "A bad address."))
    }

    /// Which account on which server this is.
    pub(crate) fn scope(&self) -> String {
        format!("{}\n{}", self.base, self.account)
    }

    pub(super) fn base(&self) -> &url::Url {
        &self.base
    }

    fn refresh_endpoint(&self) -> url::Url {
        let mut endpoint = self.base.clone();
        endpoint.set_path(&format!(
            "{}/auth/refresh",
            self.base.path().trim_end_matches('/')
        ));
        endpoint.set_query(None);
        endpoint
    }

    pub(crate) async fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Answer, ServerError> {
        self.request_with(method, path, body, &[]).await
    }

    async fn request_with(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> Result<Answer, ServerError> {
        self.request_through(None, method, path, body.into(), headers)
            .await
    }

    /// `through` is for what takes longer than the account's own client waits.
    pub(super) async fn request_through(
        &self,
        through: Option<&reqwest::Client>,
        method: Method,
        path: &str,
        body: Sent,
        headers: &[(&str, &str)],
    ) -> Result<Answer, ServerError> {
        let url = self.url(path)?;
        let client = session::current(&self.base).map_err(|_| ServerError::signed_out())?;
        if client.require_account(&self.base, &self.account).is_err() {
            return Err(ServerError::signed_out());
        }
        let device = super::device();
        let mut refreshed = false;
        let mut nonced = false;
        for _ in 0..3 {
            let used = client.access_header();
            let mut builder = through
                .unwrap_or(&client.http)
                .request(method.clone(), url.clone());
            if let Some((id, name)) = &device {
                builder = builder.header("X-Misty-Device", id.as_str());
                if let Ok(value) = HeaderValue::from_str(&segment(name)) {
                    builder = builder.header(HeaderName::from_static("x-misty-device-name"), value);
                }
            }
            builder = builder
                .header(session::TOKEN_TRANSPORT.0, session::TOKEN_TRANSPORT.1)
                .header("X-Misty-CSRF", "1")
                .header("X-Misty-App-Version", env!("CARGO_PKG_VERSION"));
            for (name, value) in headers {
                let header_name = HeaderName::from_bytes(name.as_bytes())
                    .map_err(|_| ServerError::new(0, "bad_header", "A bad request header."))?;
                let header_value = HeaderValue::from_str(value)
                    .map_err(|_| ServerError::new(0, "bad_header", "A bad request header."))?;
                builder = builder.header(header_name, header_value);
            }
            match &body {
                Sent::Json(body) => {
                    builder = builder
                        .header(CONTENT_TYPE, "application/json")
                        .body(body.to_string());
                }
                Sent::Bytes(bytes) => {
                    builder = builder
                        .header(CONTENT_TYPE, "application/octet-stream")
                        .header(CONTENT_LENGTH, bytes.len())
                        .body(bytes.clone());
                }
                Sent::Nothing => {}
            }
            let builder = client
                .authorize(builder, &method, &url, Token::Access)
                .map_err(|_| ServerError::signed_out())?;
            let response = builder.send().await.map_err(|_| ServerError::offline())?;
            let status = response.status().as_u16();
            if client.heard(status, response.headers()) && !nonced {
                nonced = true;
                continue;
            }
            match client.capture(&self.base, response.headers()) {
                Ok(Captured::Ended) => return Err(ServerError::signed_out()),
                Ok(Captured::Signed | Captured::Nothing) => {}
                Err(_) => return Err(ServerError::signed_out()),
            }
            if status == 401 && !refreshed {
                refreshed = true;
                let answer = client
                    .rotate(self.refresh_endpoint(), used)
                    .await
                    .map_err(|_| ServerError::offline())?;
                if answer.ended || !(200..300).contains(&answer.status) {
                    return Err(ServerError::signed_out());
                }
                continue;
            }
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            if (300..400).contains(&status) {
                return Ok(Answer {
                    status,
                    location,
                    headers: response.headers().clone(),
                    body: Vec::new(),
                });
            }
            let headers = response.headers().clone();
            let body = body_of(response).await?;
            return Ok(Answer {
                status,
                location,
                headers,
                body,
            });
        }
        Err(ServerError::signed_out())
    }

    pub(crate) async fn json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T, ServerError> {
        self.json_with_headers(method, path, body, &[]).await
    }

    pub(crate) async fn json_with_headers<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> Result<T, ServerError> {
        let answer = self.request_with(method, path, body, headers).await?;
        if !(200..300).contains(&answer.status) {
            return Err(ServerError::of_answer(answer.status, &answer.body));
        }
        serde_json::from_slice(&answer.body).map_err(|_| {
            ServerError::new(
                answer.status,
                "bad_answer",
                "The server sent an answer Misty can't read.",
            )
        })
    }

    pub(crate) async fn get_bytes(&self, path: &str, most: usize) -> Result<Vec<u8>, ServerError> {
        let answer = self.request(Method::GET, path, None).await?;
        if (200..300).contains(&answer.status) {
            if answer.body.len() > most {
                return Err(too_big());
            }
            return Ok(answer.body);
        }
        if !(300..400).contains(&answer.status) {
            return Err(ServerError::of_answer(answer.status, &answer.body));
        }
        let location = answer.location.ok_or_else(|| {
            ServerError::new(answer.status, "bad_answer", "The server sent no address.")
        })?;
        let url = self
            .url_or_absolute(&location)
            .ok_or_else(|| ServerError::new(0, "bad_target", "A bad download address."))?;
        let response = self
            .transfer
            .get(url)
            .send()
            .await
            .map_err(|_| ServerError::offline())?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(ServerError::new(
                status,
                "download_failed",
                "The download didn't go through.",
            ));
        }
        let mut stream = response.bytes_stream();
        let mut body = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| ServerError::offline())?;
            if body.len() + chunk.len() > most {
                return Err(too_big());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    pub(crate) async fn put_file(
        &self,
        target: &Value,
        file: &Path,
        offset: u64,
        length: u64,
    ) -> Result<Option<String>, ServerError> {
        let url = target["url"]
            .as_str()
            .and_then(|url| reqwest::Url::parse(url).ok())
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .ok_or_else(|| {
                ServerError::new(
                    0,
                    "bad_target",
                    "The server sent an address Misty can't use.",
                )
            })?;
        let method = match target["method"]
            .as_str()
            .unwrap_or("PUT")
            .to_ascii_uppercase()
            .as_str()
        {
            "PUT" => Method::PUT,
            "POST" => Method::POST,
            _ => {
                return Err(ServerError::new(
                    0,
                    "bad_target",
                    "The server asked for an upload Misty can't make.",
                ))
            }
        };
        let mut builder = self
            .transfer
            .request(method, url)
            .header(CONTENT_LENGTH, length.to_string())
            .body(reqwest::Body::wrap_stream(file_stream(
                file.to_path_buf(),
                offset,
                length,
            )));
        if let Some(headers) = target["headers"].as_object() {
            for (name, value) in headers {
                let lower = name.to_ascii_lowercase();
                if matches!(lower.as_str(), "content-length" | "host" | "connection") {
                    continue;
                }
                if let Some(value) = value.as_str() {
                    builder = builder.header(name.as_str(), value);
                }
            }
        }
        let response = builder.send().await.map_err(|_| ServerError::offline())?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(ServerError::new(
                status,
                "upload_failed",
                "The upload didn't go through.",
            ));
        }
        Ok(response
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned))
    }

    pub(crate) async fn download(
        &self,
        path: &str,
        to: &Path,
        most: u64,
    ) -> Result<u64, ServerError> {
        let answer = self.request(Method::GET, path, None).await?;
        let response = if (300..400).contains(&answer.status) {
            let location = answer.location.ok_or_else(|| {
                ServerError::new(answer.status, "bad_answer", "The server sent no address.")
            })?;
            let url = self
                .url_or_absolute(&location)
                .ok_or_else(|| ServerError::new(0, "bad_target", "A bad download address."))?;
            let response = self
                .transfer
                .get(url)
                .send()
                .await
                .map_err(|_| ServerError::offline())?;
            let status = response.status().as_u16();
            if !(200..300).contains(&status) {
                return Err(ServerError::new(
                    status,
                    "download_failed",
                    "The download didn't go through.",
                ));
            }
            Some(response)
        } else if (200..300).contains(&answer.status) {
            None
        } else {
            return Err(ServerError::of_answer(answer.status, &answer.body));
        };
        let partial = to.with_extension(format!("{}.part", uuid::Uuid::new_v4().simple()));
        let written = match response {
            Some(response) => write_stream(response, &partial, most).await,
            None => {
                if answer.body.len() as u64 > most {
                    Err(too_big())
                } else {
                    ::files::fs::write(&partial, &answer.body)
                        .map(|()| answer.body.len() as u64)
                        .map_err(io_error)
                }
            }
        };
        match written {
            Ok(size) => {
                ::files::fs::rename(&partial, to).map_err(|error| {
                    let _ = ::files::fs::remove_file(&partial);
                    io_error(error)
                })?;
                Ok(size)
            }
            Err(error) => {
                let _ = ::files::fs::remove_file(&partial);
                Err(error)
            }
        }
    }

    fn url_or_absolute(&self, location: &str) -> Option<reqwest::Url> {
        let url = self.base.join(location).ok()?;
        matches!(url.scheme(), "http" | "https").then_some(url)
    }
}

fn too_big() -> ServerError {
    ServerError::new(0, "too_big", "That file is too big to fetch here.")
}

fn io_error(error: std::io::Error) -> ServerError {
    ServerError::new(0, "io", format!("Misty couldn't save the file: {error}"))
}

async fn write_stream(
    response: reqwest::Response,
    to: &Path,
    most: u64,
) -> Result<u64, ServerError> {
    let mut file = ::files::fs::File::create(to).map_err(io_error)?;
    let mut stream = response.bytes_stream();
    let mut total = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ServerError::offline())?;
        total += chunk.len() as u64;
        if total > most {
            return Err(too_big());
        }
        file.write_all(&chunk).map_err(io_error)?;
    }
    file.flush().map_err(io_error)?;
    Ok(total)
}

fn file_stream(
    path: std::path::PathBuf,
    offset: u64,
    length: u64,
) -> impl futures_util::Stream<Item = Result<Vec<u8>, std::io::Error>> + Send + 'static {
    let (send, receive) = tokio::sync::mpsc::channel::<Result<Vec<u8>, std::io::Error>>(4);
    std::thread::spawn(move || {
        let opened = ::files::fs::File::open(&path).and_then(|mut file| {
            file.seek(SeekFrom::Start(offset))?;
            Ok(file)
        });
        let mut file = match opened {
            Ok(file) => file,
            Err(error) => {
                let _ = send.blocking_send(Err(error));
                return;
            }
        };
        let mut left = length;
        while left > 0 {
            let mut buffer = vec![0u8; CHUNK.min(left as usize)];
            match file.read(&mut buffer) {
                Ok(0) => {
                    let _ = send.blocking_send(Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "The file got shorter while it was uploading.",
                    )));
                    return;
                }
                Ok(read) => {
                    buffer.truncate(read);
                    left -= read as u64;
                    if send.blocking_send(Ok(buffer)).is_err() {
                        return;
                    }
                }
                Err(error) => {
                    let _ = send.blocking_send(Err(error));
                    return;
                }
            }
        }
    });
    futures_util::stream::unfold(receive, |mut receive| async move {
        receive.recv().await.map(|item| (item, receive))
    })
}

async fn body_of(response: reqwest::Response) -> Result<Vec<u8>, ServerError> {
    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ServerError::offline())?;
        if body.len() + chunk.len() > MAX_ANSWER {
            return Err(ServerError::new(
                0,
                "too_long",
                "The server's answer was too long.",
            ));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

const PATH_SEGMENT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

pub(crate) fn segment(text: &str) -> String {
    percent_encoding::utf8_percent_encode(text, PATH_SEGMENT).to_string()
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;

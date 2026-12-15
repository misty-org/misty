use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

pub(crate) const USUAL_PORT: u16 = 47601;
pub(crate) const CLOSED_MESSAGE: &str =
    "Misty is closed, so this Misty tool can't run. Open Misty and try again.";
const REQUEST_LIMIT: usize = 1 << 20;
const READ_DEADLINE: Duration = Duration::from_secs(10);

/// Paths forwarded through the host MCP proxy when Misty is running.
/// Includes both Misty's built-in `/mcp` endpoint and the shared OAuth gateway `/mcp/upstream/*`.
#[allow(dead_code)]
pub(crate) fn is_forwarded_path(path: &str) -> bool {
    let bare = path.split('?').next().unwrap_or(path);
    bare == "/mcp" || bare.starts_with("/mcp/upstream/")
}

#[derive(Default)]
struct Upstream {
    port: Option<u16>,
    client: Option<u64>,
}

#[derive(Default)]
pub(crate) struct McpProxy {
    port: tokio::sync::OnceCell<u16>,
    upstream: Arc<Mutex<Upstream>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl McpProxy {
    pub(crate) fn set_upstream(&self, client: u64, port: Option<u16>) {
        let mut upstream = lock(&self.upstream);
        match port {
            Some(port) => {
                upstream.port = Some(port);
                upstream.client = Some(client);
            }
            None if upstream.client == Some(client) => *upstream = Upstream::default(),
            None => {}
        }
    }

    pub(crate) fn client_gone(&self, client: u64) {
        self.set_upstream(client, None);
    }

    #[cfg(test)]
    pub(crate) fn upstream(&self) -> Option<u16> {
        lock(&self.upstream).port
    }

    pub(crate) async fn port(&self, preferred: u16) -> std::io::Result<u16> {
        let upstream = Arc::clone(&self.upstream);
        self.port
            .get_or_try_init(|| async move {
                let listener = match TcpListener::bind(("127.0.0.1", preferred)).await {
                    Ok(listener) => listener,
                    Err(_) => TcpListener::bind(("127.0.0.1", 0)).await?,
                };
                let port = listener.local_addr()?.port();
                tokio::spawn(accept(listener, upstream));
                Ok(port)
            })
            .await
            .copied()
    }
}

async fn accept(listener: TcpListener, upstream: Arc<Mutex<Upstream>>) {
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                tracing::warn!(%error, "accepting an engine's Misty tool connection failed");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let target = lock(&upstream).port;
        tokio::spawn(async move {
            if let Err(error) = serve(stream, target).await {
                tracing::debug!(%error, "an engine's Misty tool connection ended");
            }
        });
    }
}

async fn serve(mut stream: TcpStream, target: Option<u16>) -> std::io::Result<()> {
    if let Some(port) = target {
        if let Ok(mut app) = TcpStream::connect(("127.0.0.1", port)).await {
            tokio::io::copy_bidirectional(&mut stream, &mut app).await?;
            return Ok(());
        }
    }
    let request = tokio::time::timeout(READ_DEADLINE, read_request(&mut stream))
        .await
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))??;
    let response = answer_closed(&request);
    stream.write_all(&response).await?;
    stream.shutdown().await
}

pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) authorized: bool,
    pub(crate) body: Vec<u8>,
}

async fn read_request(stream: &mut TcpStream) -> std::io::Result<Request> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        if let Some(at) = find(&buffer, b"\r\n\r\n") {
            break at;
        }
        if buffer.len() > REQUEST_LIMIT {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let (mut request, length) = parse_head(&buffer[..head_end])?;
    if length > REQUEST_LIMIT {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut body = buffer[head_end + 4..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);
    request.body = body;
    Ok(request)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub(crate) fn parse_head(head: &[u8]) -> std::io::Result<(Request, usize)> {
    let text = std::str::from_utf8(head).map_err(|_| std::io::ErrorKind::InvalidData)?;
    let mut lines = text.split("\r\n");
    let method = lines
        .next()
        .and_then(|line| line.split(' ').next())
        .unwrap_or("")
        .to_owned();
    let mut length = 0;
    let mut authorized = false;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().map_err(|_| std::io::ErrorKind::InvalidData)?;
        } else if name.eq_ignore_ascii_case("authorization") {
            authorized = value
                .strip_prefix("Bearer ")
                .is_some_and(|token| !token.trim().is_empty());
        }
    }
    Ok((
        Request {
            method,
            authorized,
            body: Vec::new(),
        },
        length,
    ))
}

fn reply_to(message: &Value) -> Option<Value> {
    let id = message.get("id").filter(|id| !id.is_null())?.clone();
    if message["method"].as_str() == Some("tools/call") {
        return Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [{ "type": "text", "text": CLOSED_MESSAGE }],
                "isError": true,
            },
        }));
    }
    Some(json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": -32000, "message": CLOSED_MESSAGE },
    }))
}

fn http(status: &str, body: Option<&Value>) -> Vec<u8> {
    let text = body.map(Value::to_string).unwrap_or_default();
    let kind = if body.is_some() {
        "Content-Type: application/json\r\n"
    } else {
        ""
    };
    format!(
        "HTTP/1.1 {status}\r\n{kind}Content-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    )
    .into_bytes()
}

pub(crate) fn answer_closed(request: &Request) -> Vec<u8> {
    if !request.authorized {
        return http("401 Unauthorized", None);
    }
    if request.method != "POST" {
        return http("405 Method Not Allowed", None);
    }
    let Ok(message) = serde_json::from_slice::<Value>(&request.body) else {
        return http("400 Bad Request", None);
    };
    let replies: Vec<Value> = match &message {
        Value::Array(batch) => batch.iter().filter_map(reply_to).collect(),
        single => reply_to(single).into_iter().collect(),
    };
    match (message.is_array(), replies.len()) {
        (_, 0) => http("202 Accepted", None),
        (false, _) => http("200 OK", replies.first()),
        (true, _) => http("200 OK", Some(&Value::Array(replies))),
    }
}

#[cfg(test)]
#[path = "mcp_proxy_tests.rs"]
mod tests;

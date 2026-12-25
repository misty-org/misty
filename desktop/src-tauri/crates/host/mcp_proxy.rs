use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use crate::mcp_server::{HostMcpServer, CALLER_GONE, WINDOW_CLOSED_MESSAGE};

pub(crate) const USUAL_PORT: u16 = 47601;
pub(crate) const CLOSED_MESSAGE: &str = WINDOW_CLOSED_MESSAGE;
const REQUEST_LIMIT: usize = 1 << 20;
const READ_DEADLINE: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Upstream {
    port: Option<u16>,
    client: Option<u64>,
}

pub(crate) struct McpProxy {
    port: tokio::sync::OnceCell<u16>,
    upstream: Arc<Mutex<Upstream>>,
    host_server: Arc<Mutex<Option<Arc<HostMcpServer>>>>,
}

impl Default for McpProxy {
    fn default() -> Self {
        Self {
            port: tokio::sync::OnceCell::new(),
            upstream: Arc::new(Mutex::new(Upstream::default())),
            host_server: Arc::new(Mutex::new(None)),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl McpProxy {
    pub(crate) fn attach_host_server(&self, server: Arc<HostMcpServer>) {
        *lock(&self.host_server) = Some(server);
    }

    pub(crate) fn host_server(&self) -> Option<Arc<HostMcpServer>> {
        lock(&self.host_server).clone()
    }

    pub(crate) fn set_upstream(&self, client: u64, port: Option<u16>) {
        let mut upstream = lock(&self.upstream);
        let changed = match port {
            Some(port) => {
                let prev = upstream.port;
                upstream.port = Some(port);
                upstream.client = Some(client);
                prev != Some(port)
            }
            None if upstream.client == Some(client) => {
                let prev = upstream.port;
                *upstream = Upstream::default();
                prev.is_some()
            }
            None => false,
        };
        drop(upstream);
        if changed {
            if let Some(server) = self.host_server() {
                server.notify_tools_list_changed();
            }
        }
    }

    pub(crate) fn client_gone(&self, client: u64) {
        self.set_upstream(client, None);
    }

    pub(crate) fn upstream_port(&self) -> Option<u16> {
        lock(&self.upstream).port
    }

    #[cfg(test)]
    pub(crate) fn upstream(&self) -> Option<u16> {
        self.upstream_port()
    }

    pub(crate) async fn port(&self, preferred: u16) -> std::io::Result<u16> {
        let upstream = Arc::clone(&self.upstream);
        let host_server = Arc::clone(&self.host_server);
        self.port
            .get_or_try_init(|| async move {
                let listener = match TcpListener::bind(("127.0.0.1", preferred)).await {
                    Ok(listener) => listener,
                    Err(_) => TcpListener::bind(("127.0.0.1", 0)).await?,
                };
                let port = listener.local_addr()?.port();
                tokio::spawn(accept(listener, upstream, host_server));
                Ok(port)
            })
            .await
            .copied()
    }
}

async fn accept(
    listener: TcpListener,
    upstream: Arc<Mutex<Upstream>>,
    host_server: Arc<Mutex<Option<Arc<HostMcpServer>>>>,
) {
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
        let host = lock(&host_server).clone();
        tokio::spawn(async move {
            if let Err(error) = serve(stream, target, host).await {
                tracing::debug!(%error, "an engine's Misty tool connection ended");
            }
        });
    }
}

async fn serve(
    mut stream: TcpStream,
    target: Option<u16>,
    host: Option<Arc<HostMcpServer>>,
) -> std::io::Result<()> {
    let raw = tokio::time::timeout(READ_DEADLINE, read_raw_request(&mut stream))
        .await
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))??;

    // Token-routed dispatch: host-issued tokens are answered DIRECTLY by host with zero desktop window!
    if let (Some(server), Some(token)) = (&host, raw.request.token.as_deref()) {
        if server.is_host_token(token) {
            let (mut incoming, mut outgoing) = stream.split();
            let (hung_up, gone) = tokio::sync::watch::channel(false);
            let answer =
                CALLER_GONE.scope(gone, answer_host(server, &raw.request, target.is_some()));
            tokio::pin!(answer);
            // The answer always runs to its end, so a write isn't cut in half; only a waiting approval looks at this.
            let response = tokio::select! {
                response = &mut answer => response,
                () = until_closed(&mut incoming) => {
                    let _ = hung_up.send(true);
                    answer.await
                }
            };
            outgoing.write_all(&response).await?;
            return outgoing.shutdown().await;
        }
    }

    // App-issued tokens forward to the desktop app upstream when open.
    if let Some(port) = target {
        if let Ok(mut app) = TcpStream::connect(("127.0.0.1", port)).await {
            app.write_all(&raw.raw_bytes).await?;
            tokio::io::copy_bidirectional(&mut stream, &mut app).await?;
            return Ok(());
        }
    }

    let response = answer_closed(&raw.request);
    stream.write_all(&response).await?;
    stream.shutdown().await
}

/// Returns once the other side closes the connection.
async fn until_closed(incoming: &mut (impl tokio::io::AsyncRead + Unpin)) {
    let mut rest = [0u8; 256];
    while !matches!(incoming.read(&mut rest).await, Ok(0) | Err(_)) {}
}

struct RawRequest {
    request: Request,
    raw_bytes: Vec<u8>,
}

pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) authorized: bool,
    pub(crate) token: Option<String>,
    pub(crate) session_id: Option<String>,
    pub(crate) body: Vec<u8>,
}

async fn read_raw_request(stream: &mut TcpStream) -> std::io::Result<RawRequest> {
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
    let total_needed = head_end + 4 + length;
    while buffer.len() < total_needed {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    let body_end = total_needed.min(buffer.len());
    request.body = buffer[head_end + 4..body_end].to_vec();
    buffer.truncate(body_end);
    Ok(RawRequest {
        request,
        raw_bytes: buffer,
    })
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
    let mut token: Option<String> = None;
    let mut session_id: Option<String> = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().map_err(|_| std::io::ErrorKind::InvalidData)?;
        } else if name.eq_ignore_ascii_case("authorization") {
            token = value
                .strip_prefix("Bearer ")
                .map(str::trim)
                .filter(|tok| !tok.is_empty())
                .map(str::to_owned);
        } else if name.eq_ignore_ascii_case("mcp-session-id") && !value.is_empty() {
            session_id = Some(value.to_owned());
        }
    }
    let authorized = token.is_some();
    Ok((
        Request {
            method,
            authorized,
            token,
            session_id,
            body: Vec::new(),
        },
        length,
    ))
}

async fn answer_host(server: &HostMcpServer, request: &Request, window_open: bool) -> Vec<u8> {
    let Some(token) = request.token.as_deref() else {
        return http("401 Unauthorized", None, None);
    };
    if request.method == "GET" {
        // SSE/poll notification delivery for pending tools/list_changed notices.
        let notes = request
            .session_id
            .as_deref()
            .map(|sid| server.take_pending_notifications(sid))
            .unwrap_or_default();
        return http(
            "200 OK",
            Some(&Value::Array(notes)),
            request.session_id.as_deref(),
        );
    }
    if request.method != "POST" {
        return http("405 Method Not Allowed", None, None);
    }
    let Ok(message) = serde_json::from_slice::<Value>(&request.body) else {
        return http("400 Bad Request", None, None);
    };
    let mut replies = Vec::new();
    let mut out_session = request.session_id.clone();
    match &message {
        Value::Array(batch) => {
            for item in batch {
                if let Some(reply) = server
                    .handle_rpc(token, out_session.as_deref(), item, window_open)
                    .await
                {
                    if let Some(sid) = reply["result"]["sessionId"].as_str() {
                        out_session = Some(sid.to_owned());
                    }
                    replies.push(reply);
                }
            }
        }
        single => {
            if let Some(reply) = server
                .handle_rpc(token, out_session.as_deref(), single, window_open)
                .await
            {
                if let Some(sid) = reply["result"]["sessionId"].as_str() {
                    out_session = Some(sid.to_owned());
                }
                replies.push(reply);
            }
        }
    }
    match (message.is_array(), replies.len()) {
        (_, 0) => http("202 Accepted", None, out_session.as_deref()),
        (false, _) => http("200 OK", replies.first(), out_session.as_deref()),
        (true, _) => http(
            "200 OK",
            Some(&Value::Array(replies)),
            out_session.as_deref(),
        ),
    }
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

fn http(status: &str, body: Option<&Value>, session_id: Option<&str>) -> Vec<u8> {
    let text = body.map(Value::to_string).unwrap_or_default();
    let kind = if body.is_some() {
        "Content-Type: application/json\r\n"
    } else {
        ""
    };
    let sid = session_id
        .map(|s| format!("Mcp-Session-Id: {s}\r\n"))
        .unwrap_or_default();
    format!(
        "HTTP/1.1 {status}\r\n{kind}{sid}Content-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    )
    .into_bytes()
}

pub(crate) fn answer_closed(request: &Request) -> Vec<u8> {
    if !request.authorized {
        return http("401 Unauthorized", None, None);
    }
    if request.method != "POST" {
        return http("405 Method Not Allowed", None, None);
    }
    let Ok(message) = serde_json::from_slice::<Value>(&request.body) else {
        return http("400 Bad Request", None, None);
    };
    let replies: Vec<Value> = match &message {
        Value::Array(batch) => batch.iter().filter_map(reply_to).collect(),
        single => reply_to(single).into_iter().collect(),
    };
    match (message.is_array(), replies.len()) {
        (_, 0) => http("202 Accepted", None, None),
        (false, _) => http("200 OK", replies.first(), None),
        (true, _) => http("200 OK", Some(&Value::Array(replies)), None),
    }
}

#[cfg(test)]
#[path = "mcp_proxy_tests.rs"]
mod tests;

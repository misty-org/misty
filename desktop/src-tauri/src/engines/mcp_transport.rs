//! Speaks to an MCP server over its input and output, over HTTP or over an event stream.

use super::*;

pub(super) fn initialize_payload() -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": CLIENT_NAME, "version": crate::config::host::version() },
        },
    })
}

pub(super) fn notification_payload(method: &str) -> Value {
    json!({ "jsonrpc": "2.0", "method": method })
}

pub(super) fn rpc_error_text(error: &Value) -> String {
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("The MCP server returned an error");
    match error.get("code").and_then(Value::as_i64) {
        Some(code) => format!("{message} (code {code})"),
        None => message.to_owned(),
    }
}

pub(super) fn build_http_client(url: &str, timeout: Duration) -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut builder = reqwest::Client::builder()
        .user_agent(format!("Misty/{}", crate::config::host::version()))
        .timeout(timeout);
    if is_loopback_url(url) {
        builder = builder.no_proxy();
    } else {
        builder = crate::config::proxy::apply_to_client(builder);
    }
    builder
        .build()
        .map_err(|error| format!("HTTP client unavailable: {error}"))
}

pub(super) fn outbound_value(target: &ProbeTarget, value: &str) -> String {
    if target.from_workspace {
        value.to_owned()
    } else {
        expand_env(value)
    }
}

pub(super) fn parse_http_rpc_response(body: &str, id: i64) -> Option<Value> {
    let trimmed = body.trim();
    if trimmed.starts_with('{') {
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            if value.get("id").and_then(Value::as_i64) == Some(id) {
                return Some(value);
            }
        }
    }
    let mut data_buf = String::new();
    for line in body.lines().chain(std::iter::once("")) {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("data:") {
            data_buf.push_str(rest.trim_start());
            continue;
        }
        if trimmed.is_empty() && !data_buf.is_empty() {
            if let Ok(value) = serde_json::from_str::<Value>(&data_buf) {
                if value.get("id").and_then(Value::as_i64) == Some(id) {
                    return Some(value);
                }
            }
            data_buf.clear();
        }
    }
    None
}

pub(super) fn http_error_text(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        return "Timed out waiting for the MCP server.".to_owned();
    }
    let detail = error.to_string();
    if error.is_connect() || detail.contains("connect") {
        return "Couldn't connect (the server isn't running or the address can't be reached)."
            .to_owned();
    }
    detail
}

pub(super) struct LineReader<R> {
    pub(super) inner: BufReader<R>,
    pub(super) buffer: Vec<u8>,
    pub(super) limit: usize,
    pub(super) dropping: bool,
}

impl<R: tokio::io::AsyncRead + Unpin> LineReader<R> {
    pub(super) fn new(inner: R) -> Self {
        Self {
            inner: BufReader::new(inner),
            buffer: Vec::new(),
            limit: MAX_LINE_BYTES,
            dropping: false,
        }
    }

    pub(super) async fn next_line(&mut self, out: &mut Vec<u8>) -> std::io::Result<usize> {
        loop {
            if let Some(idx) = self.buffer.iter().position(|b| *b == b'\n') {
                if self.dropping {
                    self.buffer.drain(..=idx);
                    self.dropping = false;
                    return Ok(1);
                }
                out.extend_from_slice(&self.buffer[..idx]);
                let consumed = idx + 1;
                self.buffer.drain(..consumed);
                return Ok(consumed);
            }
            if self.dropping {
                self.buffer.clear();
            } else if self.buffer.len() > self.limit {
                self.dropping = true;
                self.buffer.clear();
            }
            let mut chunk = [0u8; 8192];
            let read = self.inner.read(&mut chunk).await?;
            if read == 0 {
                if self.buffer.is_empty() {
                    return Ok(0);
                }
                out.extend_from_slice(&self.buffer);
                let total = self.buffer.len();
                self.buffer.clear();
                return Ok(total);
            }
            self.buffer.extend_from_slice(&chunk[..read]);
        }
    }
}

pub(super) async fn write_stdio_json(
    stdin: &mut tokio::process::ChildStdin,
    message: &Value,
) -> Result<(), String> {
    let mut text = serde_json::to_string(message).map_err(|e| e.to_string())?;
    text.push('\n');
    stdin
        .write_all(text.as_bytes())
        .await
        .map_err(|e| format!("Couldn't write to the server: {e}"))?;
    stdin
        .flush()
        .await
        .map_err(|e| format!("Couldn't write to the server: {e}"))
}

pub(super) async fn read_stdio_result<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut LineReader<R>,
    id: i64,
) -> Result<Value, String> {
    let mut line = Vec::new();
    for _ in 0..400 {
        line.clear();
        let read = reader
            .next_line(&mut line)
            .await
            .map_err(|e| format!("Couldn't read server output: {e}"))?;
        if read == 0 {
            return Err("The MCP server exited before replying.".to_owned());
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(text.trim()) else {
            continue;
        };
        if value.get("id").and_then(Value::as_i64) != Some(id) {
            continue;
        }
        if let Some(error) = value.get("error") {
            return Err(rpc_error_text(error));
        }
        return Ok(value.get("result").cloned().unwrap_or(Value::Null));
    }
    Err("The MCP server sent no JSON-RPC response Misty recognized.".to_owned())
}

pub(super) async fn finish_stdio_process(pid: u32, child: &mut tokio::process::Child) {
    if pid != 0 {
        crate::config::support::kill_process_group(pid);
    }
    let _ = child.start_kill();
    let _ = child.wait().await;
}

pub(super) fn spawn_stdio(target: &ProbeTarget) -> Result<tokio::process::Child, String> {
    let command = target
        .command
        .as_deref()
        .ok_or_else(|| "The MCP server config has no command to run.".to_owned())?;
    let mut cmd = launch_command(command);
    cmd.args(&target.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    cmd.envs(crate::config::support::child_env());
    if let Some(cwd) = target.cwd.as_deref() {
        cmd.current_dir(cwd);
    }
    for (key, value) in &target.env {
        cmd.env(key, outbound_value(target, value));
    }
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    crate::config::support::hide_console_tokio(&mut cmd);
    cmd.spawn()
        .map_err(|e| format!("Couldn't start \"{command}\": {e}"))
}

pub(super) enum TransportOutcome<T> {
    Ok(T),
    NeedsAuth(String),
    Failed(String),
}

pub(super) struct DiscoveredSession {
    pub(super) initialized: Value,
    pub(super) tools: Vec<Value>,
}

pub(super) async fn discover_stdio(target: &ProbeTarget) -> TransportOutcome<DiscoveredSession> {
    let mut child = match spawn_stdio(target) {
        Ok(child) => child,
        Err(message) => return TransportOutcome::Failed(message),
    };
    let pid = child.id().unwrap_or(0);
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        finish_stdio_process(pid, &mut child).await;
        return TransportOutcome::Failed("Couldn't open stdio pipes for MCP server.".to_owned());
    };
    let mut reader = LineReader::new(stdout);
    let fut = async {
        write_stdio_json(&mut stdin, &initialize_payload()).await?;
        let initialized = read_stdio_result(&mut reader, 1).await?;
        write_stdio_json(
            &mut stdin,
            &notification_payload("notifications/initialized"),
        )
        .await?;
        let mut tools = Vec::new();
        let mut cursor: Option<String> = None;
        let mut req_id = 2_i64;
        for _ in 0..MAX_TOOL_PAGES {
            let params = match &cursor {
                Some(c) => json!({ "cursor": c }),
                None => json!({}),
            };
            write_stdio_json(
                &mut stdin,
                &json!({ "jsonrpc": "2.0", "id": req_id, "method": "tools/list", "params": params }),
            )
            .await?;
            let page = read_stdio_result(&mut reader, req_id).await?;
            req_id += 1;
            if let Some(items) = page.get("tools").and_then(Value::as_array) {
                tools.extend(items.iter().cloned());
                if tools.len() >= MAX_TOOLS {
                    tools.truncate(MAX_TOOLS);
                    break;
                }
            }
            cursor = page
                .get("nextCursor")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(str::to_owned);
            if cursor.is_none() {
                break;
            }
        }
        Ok::<DiscoveredSession, String>(DiscoveredSession { initialized, tools })
    };
    let outcome = tokio::time::timeout(STDIO_TIMEOUT, fut).await;
    drop(stdin);
    finish_stdio_process(pid, &mut child).await;
    match outcome {
        Ok(Ok(session)) => TransportOutcome::Ok(session),
        Ok(Err(message)) => TransportOutcome::Failed(message),
        Err(_) => TransportOutcome::Failed(format!(
            "Timed out waiting for stdio handshake ({}s).",
            STDIO_TIMEOUT.as_secs()
        )),
    }
}

pub(super) async fn discover_http(
    target: &ProbeTarget,
    prefer_sse: bool,
) -> TransportOutcome<DiscoveredSession> {
    let Some(raw_url) = target.url.as_deref() else {
        return TransportOutcome::Failed("The MCP server config has no URL.".to_owned());
    };
    let url = outbound_value(target, raw_url);
    if prefer_sse {
        let sse = discover_legacy_sse(target, &url).await;
        if !matches!(sse, TransportOutcome::Failed(_)) {
            return sse;
        }
        // Fallback to Streamable HTTP if the endpoint actually speaks Streamable HTTP.
        if let TransportOutcome::Ok(ok) = discover_streamable_http(target, &url).await {
            return TransportOutcome::Ok(ok);
        }
        return sse;
    }
    match discover_streamable_http(target, &url).await {
        TransportOutcome::Ok(ok) => TransportOutcome::Ok(ok),
        TransportOutcome::NeedsAuth(msg) => TransportOutcome::NeedsAuth(msg),
        TransportOutcome::Failed(err) => {
            if err.contains("HTTP 404") || err.contains("HTTP 405") {
                if let TransportOutcome::Ok(ok) = discover_legacy_sse(target, &url).await {
                    return TransportOutcome::Ok(ok);
                }
            }
            TransportOutcome::Failed(err)
        }
    }
}

pub(super) async fn discover_streamable_http(
    target: &ProbeTarget,
    url: &str,
) -> TransportOutcome<DiscoveredSession> {
    let client = match build_http_client(url, HTTP_TIMEOUT) {
        Ok(c) => c,
        Err(msg) => return TransportOutcome::Failed(msg),
    };
    let send = |session: Option<String>, body: Value| {
        let mut req = client
            .post(url)
            .header(
                reqwest::header::ACCEPT,
                "application/json, text/event-stream",
            )
            .header("mcp-protocol-version", PROTOCOL_VERSION)
            .json(&body);
        for (k, v) in &target.headers {
            req = req.header(k, outbound_value(target, v));
        }
        if let Some(session) = session {
            req = req.header("mcp-session-id", session);
        }
        req.send()
    };

    let response = match send(None, initialize_payload()).await {
        Ok(resp) => resp,
        Err(err) => return TransportOutcome::Failed(http_error_text(&err)),
    };
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return TransportOutcome::NeedsAuth(format!(
            "The server requires authentication (HTTP {}).",
            status.as_u16()
        ));
    }
    if !status.is_success() {
        return TransportOutcome::Failed(format!("Server returned HTTP {}.", status.as_u16()));
    }
    let session = response
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body = match response.text().await {
        Ok(text) => text,
        Err(err) => {
            return TransportOutcome::Failed(format!("Couldn't read server response: {err}"))
        }
    };
    let Some(init_msg) = parse_http_rpc_response(&body, 1) else {
        return TransportOutcome::Failed(
            "The server did not return a recognized MCP initialize response.".to_owned(),
        );
    };
    if let Some(error) = init_msg.get("error") {
        return TransportOutcome::Failed(rpc_error_text(error));
    }
    let initialized = init_msg.get("result").cloned().unwrap_or(Value::Null);
    let _ = send(
        session.clone(),
        notification_payload("notifications/initialized"),
    )
    .await;

    let mut tools = Vec::new();
    let mut cursor: Option<String> = None;
    let mut req_id = 2_i64;
    for _ in 0..MAX_TOOL_PAGES {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let resp = match send(
            session.clone(),
            json!({ "jsonrpc": "2.0", "id": req_id, "method": "tools/list", "params": params }),
        )
        .await
        {
            Ok(resp) => resp,
            Err(err) => {
                return TransportOutcome::Failed(format!(
                    "tools/list failed: {}",
                    http_error_text(&err)
                ));
            }
        };
        let code = resp.status();
        if code == reqwest::StatusCode::UNAUTHORIZED || code == reqwest::StatusCode::FORBIDDEN {
            return TransportOutcome::NeedsAuth(format!(
                "The server requires authentication (HTTP {}).",
                code.as_u16()
            ));
        }
        if !code.is_success() {
            return TransportOutcome::Failed(format!(
                "tools/list returned HTTP {}.",
                code.as_u16()
            ));
        }
        let page_text = match resp.text().await {
            Ok(text) => text,
            Err(err) => {
                return TransportOutcome::Failed(format!(
                    "Couldn't read tools/list response: {err}"
                ));
            }
        };
        let Some(page_msg) = parse_http_rpc_response(&page_text, req_id) else {
            break;
        };
        req_id += 1;
        if let Some(error) = page_msg.get("error") {
            return TransportOutcome::Failed(rpc_error_text(error));
        }
        let page = page_msg.get("result").cloned().unwrap_or(Value::Null);
        if let Some(items) = page.get("tools").and_then(Value::as_array) {
            tools.extend(items.iter().cloned());
            if tools.len() >= MAX_TOOLS {
                tools.truncate(MAX_TOOLS);
                break;
            }
        }
        cursor = page
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            .map(str::to_owned);
        if cursor.is_none() {
            break;
        }
    }

    TransportOutcome::Ok(DiscoveredSession { initialized, tools })
}

pub(super) fn read_sse_event(
    pending: &mut String,
    event_name: &mut String,
    data_buf: &mut String,
) -> Option<(String, String)> {
    while let Some(pos) = pending.find('\n') {
        let line = pending[..pos].trim_end_matches('\r').to_owned();
        pending.drain(..=pos);
        if line.is_empty() {
            if !data_buf.is_empty() {
                let ev = std::mem::take(event_name);
                let data = std::mem::take(data_buf);
                return Some((ev, data));
            }
            event_name.clear();
            continue;
        }
        if let Some(rest) = line.strip_prefix("event:") {
            *event_name = rest.trim().to_owned();
        } else if let Some(rest) = line.strip_prefix("data:") {
            if !data_buf.is_empty() {
                data_buf.push('\n');
            }
            data_buf.push_str(rest.trim_start());
        }
    }
    None
}

pub(super) async fn wait_for_sse_id<S>(
    target_id: i64,
    deadline: Instant,
    stream: &mut S,
    pending: &mut String,
    event_name: &mut String,
    data_buf: &mut String,
) -> Result<Value, String>
where
    S: futures_util::Stream<Item = reqwest::Result<bytes::Bytes>> + Unpin,
{
    loop {
        while let Some((_ev, data)) = read_sse_event(pending, event_name, data_buf) {
            if let Ok(val) = serde_json::from_str::<Value>(&data) {
                if val.get("id").and_then(Value::as_i64) == Some(target_id) {
                    if let Some(error) = val.get("error") {
                        return Err(rpc_error_text(error));
                    }
                    return Ok(val.get("result").cloned().unwrap_or(Value::Null));
                }
            }
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return Err("Timed out waiting for SSE RPC reply.".to_owned());
        };
        match tokio::time::timeout(remaining, stream.next()).await {
            Ok(Some(Ok(bytes))) => pending.push_str(&String::from_utf8_lossy(&bytes)),
            Ok(Some(Err(err))) => return Err(http_error_text(&err)),
            Ok(None) => return Err("SSE stream closed before reply arrived.".to_owned()),
            Err(_) => return Err("Timed out waiting for SSE RPC reply.".to_owned()),
        }
    }
}

pub(super) async fn discover_legacy_sse(
    target: &ProbeTarget,
    url: &str,
) -> TransportOutcome<DiscoveredSession> {
    let client = match build_http_client(url, HTTP_TIMEOUT) {
        Ok(c) => c,
        Err(msg) => return TransportOutcome::Failed(msg),
    };
    let mut req = client
        .get(url)
        .header(reqwest::header::ACCEPT, "text/event-stream");
    for (k, v) in &target.headers {
        req = req.header(k, outbound_value(target, v));
    }
    let response = match req.send().await {
        Ok(resp) => resp,
        Err(err) => return TransportOutcome::Failed(http_error_text(&err)),
    };
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return TransportOutcome::NeedsAuth(format!(
            "The server requires authentication (HTTP {}).",
            status.as_u16()
        ));
    }
    if !status.is_success() {
        return TransportOutcome::Failed(format!(
            "SSE endpoint returned HTTP {}.",
            status.as_u16()
        ));
    }

    let base_url = match url::Url::parse(url) {
        Ok(u) => u,
        Err(_) => return TransportOutcome::Failed("Invalid SSE server URL.".to_owned()),
    };
    let mut stream = response.bytes_stream();
    let mut pending = String::new();
    let mut event_name = String::new();
    let mut data_buf = String::new();
    let mut post_url: Option<url::Url> = None;

    let deadline = Instant::now() + HTTP_TIMEOUT;
    while post_url.is_none() {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return TransportOutcome::Failed(
                "Timed out waiting for SSE endpoint event.".to_owned(),
            );
        };
        let chunk = match tokio::time::timeout(remaining, stream.next()).await {
            Ok(Some(Ok(bytes))) => bytes,
            Ok(Some(Err(err))) => return TransportOutcome::Failed(http_error_text(&err)),
            Ok(None) => {
                return TransportOutcome::Failed(
                    "SSE stream closed before sending endpoint.".to_owned(),
                )
            }
            Err(_) => {
                return TransportOutcome::Failed(
                    "Timed out waiting for SSE endpoint event.".to_owned(),
                )
            }
        };
        pending.push_str(&String::from_utf8_lossy(&chunk));
        while let Some((ev, data)) = read_sse_event(&mut pending, &mut event_name, &mut data_buf) {
            if ev == "endpoint" || ev.is_empty() {
                let candidate = base_url.join(data.trim()).ok();
                if let Some(resolved) = candidate {
                    if resolved.origin() == base_url.origin() {
                        post_url = Some(resolved);
                        break;
                    }
                }
            }
        }
    }
    let endpoint = post_url.expect("checked");

    let post_rpc = |body: Value| {
        let mut r = client.post(endpoint.as_str()).json(&body);
        for (k, v) in &target.headers {
            r = r.header(k, outbound_value(target, v));
        }
        r.send()
    };

    let init_post = match post_rpc(initialize_payload()).await {
        Ok(resp) => resp,
        Err(err) => return TransportOutcome::Failed(http_error_text(&err)),
    };
    if init_post.status() == reqwest::StatusCode::UNAUTHORIZED
        || init_post.status() == reqwest::StatusCode::FORBIDDEN
    {
        return TransportOutcome::NeedsAuth(format!(
            "The server requires authentication (HTTP {}).",
            init_post.status().as_u16()
        ));
    }
    if !init_post.status().is_success() {
        return TransportOutcome::Failed(format!(
            "SSE initialize POST returned HTTP {}.",
            init_post.status().as_u16()
        ));
    }
    let initialized = match wait_for_sse_id(
        1,
        deadline,
        &mut stream,
        &mut pending,
        &mut event_name,
        &mut data_buf,
    )
    .await
    {
        Ok(val) => val,
        Err(msg) => return TransportOutcome::Failed(msg),
    };
    let _ = post_rpc(notification_payload("notifications/initialized")).await;
    if let Err(err) =
        post_rpc(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} })).await
    {
        return TransportOutcome::Failed(format!("tools/list failed: {}", http_error_text(&err)));
    }
    let tools_page = match wait_for_sse_id(
        2,
        deadline,
        &mut stream,
        &mut pending,
        &mut event_name,
        &mut data_buf,
    )
    .await
    {
        Ok(val) => val,
        Err(msg) => return TransportOutcome::Failed(msg),
    };
    let tools = tools_page
        .get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    TransportOutcome::Ok(DiscoveredSession { initialized, tools })
}

/// Shared one-shot MCP JSON-RPC call over a resolved server target (used by `mcp_apps.rs`).
pub(crate) async fn rpc_request(
    resolved: &ResolvedMcpTarget,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    match resolved.target.kind() {
        "stdio" => {
            let mut child = spawn_stdio(&resolved.target)?;
            let pid = child.id().unwrap_or(0);
            let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
                finish_stdio_process(pid, &mut child).await;
                return Err("Couldn't open stdio pipes for MCP server.".to_owned());
            };
            let mut reader = LineReader::new(stdout);
            let work = async {
                write_stdio_json(&mut stdin, &initialize_payload()).await?;
                let _ = read_stdio_result(&mut reader, 1).await?;
                write_stdio_json(
                    &mut stdin,
                    &notification_payload("notifications/initialized"),
                )
                .await?;
                write_stdio_json(
                    &mut stdin,
                    &json!({ "jsonrpc": "2.0", "id": 2, "method": method, "params": params }),
                )
                .await?;
                read_stdio_result(&mut reader, 2).await
            };
            let result = tokio::time::timeout(CALL_TIMEOUT, work).await;
            drop(stdin);
            finish_stdio_process(pid, &mut child).await;
            match result {
                Ok(inner) => inner,
                Err(_) => Err(format!("MCP request '{method}' timed out.")),
            }
        }
        "http" => {
            let raw_url = resolved
                .target
                .url
                .as_deref()
                .ok_or_else(|| "MCP server has no URL.".to_owned())?;
            let url = outbound_value(&resolved.target, raw_url);
            let client = build_http_client(&url, CALL_TIMEOUT)?;
            let send = |session: Option<String>, body: Value| {
                let mut req = client
                    .post(&url)
                    .header(
                        reqwest::header::ACCEPT,
                        "application/json, text/event-stream",
                    )
                    .header("mcp-protocol-version", PROTOCOL_VERSION)
                    .json(&body);
                for (k, v) in &resolved.target.headers {
                    req = req.header(k, outbound_value(&resolved.target, v));
                }
                if let Some(session) = session {
                    req = req.header("mcp-session-id", session);
                }
                req.send()
            };
            let init_resp = send(None, initialize_payload())
                .await
                .map_err(|err| http_error_text(&err))?;
            if init_resp.status() == reqwest::StatusCode::UNAUTHORIZED
                || init_resp.status() == reqwest::StatusCode::FORBIDDEN
            {
                return Err(
                    "This MCP server needs authentication before Misty can load its view."
                        .to_owned(),
                );
            }
            if !init_resp.status().is_success() {
                return Err(format!(
                    "MCP server returned HTTP {}.",
                    init_resp.status().as_u16()
                ));
            }
            let session = init_resp
                .headers()
                .get("mcp-session-id")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let _ = init_resp.text().await;
            let _ = send(
                session.clone(),
                notification_payload("notifications/initialized"),
            )
            .await;
            let call_resp = send(
                session,
                json!({ "jsonrpc": "2.0", "id": 2, "method": method, "params": params }),
            )
            .await
            .map_err(|err| http_error_text(&err))?;
            if !call_resp.status().is_success() {
                return Err(format!(
                    "MCP '{method}' returned HTTP {}.",
                    call_resp.status().as_u16()
                ));
            }
            let text = call_resp
                .text()
                .await
                .map_err(|err| format!("Couldn't read MCP response: {err}"))?;
            let msg = parse_http_rpc_response(&text, 2).ok_or_else(|| {
                "MCP server returned an unrecognized JSON-RPC payload.".to_owned()
            })?;
            if let Some(error) = msg.get("error") {
                return Err(rpc_error_text(error));
            }
            Ok(msg.get("result").cloned().unwrap_or(Value::Null))
        }
        _ => Err("This MCP server has neither a command nor a URL.".to_owned()),
    }
}

pub(crate) async fn rpc_list_tools(resolved: &ResolvedMcpTarget) -> Result<Vec<Value>, String> {
    let outcome = match resolved.target.kind() {
        "stdio" => discover_stdio(&resolved.target).await,
        "http" => discover_http(&resolved.target, resolved.is_sse).await,
        _ => return Err("Unsupported MCP transport.".to_owned()),
    };
    match outcome {
        TransportOutcome::Ok(session) => Ok(session.tools),
        TransportOutcome::NeedsAuth(msg) | TransportOutcome::Failed(msg) => Err(msg),
    }
}

/// Resolves a server target by server name across Misty-managed servers and user-level CLI configs
/// (never auto-spawning untrusted workspace-scoped repo commands).
pub(crate) async fn resolve_server_by_name(
    store: &Store,
    account: &str,
    server_name: &str,
) -> Option<ResolvedMcpTarget> {
    let wanted = server_name.trim();
    if wanted.is_empty() {
        return None;
    }
    // 1. Check Misty-managed servers.
    let store_clone = store.clone();
    let wanted_owned = wanted.to_owned();
    let managed = tokio::task::spawn_blocking(move || {
        let rows = load_managed_rows(&store_clone).ok()?;
        let row = rows
            .into_iter()
            .find(|r| r.enabled && r.name.eq_ignore_ascii_case(&wanted_owned))?;
        let secrets = load_sealed_secrets(&row.id).unwrap_or_default();
        Some((row, secrets))
    })
    .await
    .ok()
    .flatten();
    if let Some((row, secrets)) = managed {
        let oauth = if row.auth_mode == "oauth" {
            if let Some(url) = row.url.as_deref() {
                oauth_bearer_for_url(account, url).await
            } else {
                None
            }
        } else {
            None
        };
        return Some(managed_to_probe_target(&row, &secrets, oauth));
    }

    // 2. Check user-level CLI config sources (never unconfirmed workspace files).
    let wanted_cli = wanted.to_owned();
    tokio::task::spawn_blocking(move || {
        for source in ["claude_user", "codex_user", "grok_user", "agy_user"] {
            let entry_id = format!("{source}:{wanted_cli}");
            if let Ok(target) = crate::config::mcp::probe_target(&entry_id, None) {
                if !target.from_workspace {
                    let is_sse = target
                        .transport
                        .as_deref()
                        .is_some_and(|t| t.eq_ignore_ascii_case("sse"));
                    let supports_oauth = target
                        .url
                        .as_deref()
                        .is_some_and(|u| u.starts_with("https://"));
                    return Some(ResolvedMcpTarget {
                        server_key: entry_id,
                        server_name: wanted_cli,
                        target,
                        is_sse,
                        supports_oauth,
                    });
                }
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
}

pub(crate) async fn resolve_server_by_key(
    store: &Store,
    account: &str,
    server_key: &str,
) -> Result<ResolvedMcpTarget, String> {
    if let Some(id) = server_key.strip_prefix(MANAGED_PREFIX) {
        let store_clone = store.clone();
        let id_owned = id.to_owned();
        let (row, secrets) = tokio::task::spawn_blocking(move || -> Result<_, String> {
            let row = load_managed_row(&store_clone, &id_owned)?
                .ok_or_else(|| "That MCP server no longer exists.".to_owned())?;
            let secrets = load_sealed_secrets(&row.id).unwrap_or_default();
            Ok((row, secrets))
        })
        .await
        .map_err(|e| e.to_string())??;
        let oauth = if row.auth_mode == "oauth" {
            if let Some(url) = row.url.as_deref() {
                oauth_bearer_for_url(account, url).await
            } else {
                None
            }
        } else {
            None
        };
        return Ok(managed_to_probe_target(&row, &secrets, oauth));
    }
    let key_owned = server_key.to_owned();
    let (_, server_name) = server_key
        .split_once(':')
        .ok_or_else(|| "Invalid MCP server key.".to_owned())?;
    let server_name = server_name.to_owned();
    tokio::task::spawn_blocking(move || {
        let target = crate::config::mcp::probe_target(&key_owned, None).map_err(mcp_err_text)?;
        if target.from_workspace {
            return Err(
                "Workspace-scoped MCP servers cannot run automatically from an app view."
                    .to_owned(),
            );
        }
        let is_sse = target
            .transport
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("sse"));
        let supports_oauth = target
            .url
            .as_deref()
            .is_some_and(|u| u.starts_with("https://"));
        Ok(ResolvedMcpTarget {
            server_key: key_owned,
            server_name,
            target,
            is_sse,
            supports_oauth,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

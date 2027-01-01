//! Speaks to one MCP server: a program through its input and output, or an address over HTTP or an event stream.
//! Whatever it says is cut at a limit, and the keys it was given are taken out of it.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::process::Stdio;
use std::time::Duration;

use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Response, StatusCode};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::{Child, ChildStdin, ChildStdout};
use url::Url;
use zeroize::Zeroizing;

const PROTOCOL: &str = "2025-06-18";
/// The first start of a program may download it.
const OPENING: Duration = Duration::from_secs(60);
/// One message of a server. A longer one is never kept whole.
const MOST_BYTES: usize = 8 * 1024 * 1024;
const MOST_PAGES: usize = 20;
/// Shorter values are words like `true`, which would be taken out of everything.
const SHORTEST_KEY: usize = 6;

const TOO_LONG: &str = "It answered with more than Misty reads at once.";
const NO_ANSWER: &str = "It didn't answer in time.";

pub(super) enum How {
    Program {
        argv: Vec<String>,
        folder: Option<String>,
        env: Vec<(String, String)>,
    },
    Address {
        url: String,
        headers: Vec<(String, String)>,
        /// It speaks over an event stream, as servers did before.
        stream: bool,
    },
}

/// Everything needed to reach a server, its keys among it. Never shown, and so without `Debug`.
pub(super) struct Target {
    pub how: How,
    /// What may never be seen in anything it says.
    pub hidden: Vec<Zeroizing<String>>,
}

impl Target {
    /// Changes when anything about the server does, its keys too. It stays in memory.
    pub(super) fn mark(&self) -> u64 {
        let mut mark = DefaultHasher::new();
        match &self.how {
            How::Program { argv, folder, env } => (argv, folder, env).hash(&mut mark),
            How::Address {
                url,
                headers,
                stream,
            } => (url, headers, stream).hash(&mut mark),
        }
        mark.finish()
    }
}

#[derive(Debug)]
pub(super) enum Trouble {
    /// Nobody answers there any more, and what was asked may or may not have been done.
    Lost(String),
    /// It answered that it can't, or nothing was asked of it yet.
    Refused(String),
    /// It knows nothing of this connection any more, and did nothing. A new one may work.
    Expired,
    /// The address wants a sign-in or another key.
    SignIn,
}

impl Trouble {
    pub(super) fn text(&self) -> &str {
        match self {
            Self::Lost(why) | Self::Refused(why) => why,
            Self::Expired => "Nothing answers at its address.",
            Self::SignIn => "It wants a sign-in, or its key isn't right.",
        }
    }
}

struct Program {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
    /// Read, and not a whole line yet.
    kept: Vec<u8>,
}

struct Http {
    client: reqwest::Client,
    url: Url,
    headers: Vec<(String, String)>,
    session: Option<String>,
    version: String,
}

/// An event stream that is still open.
struct Events {
    from: Response,
    kept: Vec<u8>,
}

struct Stream {
    http: Http,
    events: Events,
}

enum Pipe {
    Program(Program),
    Http(Http),
    Stream(Stream),
}

pub(super) struct Client {
    pipe: Pipe,
    hidden: Vec<Zeroizing<String>>,
    next: i64,
    /// A message was being written when the one who asked went away.
    midway: bool,
}

impl Drop for Program {
    fn drop(&mut self) {
        if let Some(pid) = self.child.id() {
            crate::starts::registry::kill_process_group(pid);
        }
    }
}

impl Program {
    fn start(
        argv: &[String],
        folder: Option<&str>,
        env: &[(String, String)],
    ) -> Result<Self, Trouble> {
        let Some((program, rest)) = argv.split_first() else {
            return Err(Trouble::Refused("No program is set for it.".to_owned()));
        };
        let found = if cfg!(windows) {
            crate::starts::resolve::find_cli_binary(program, None)
                .map(|path| path.to_string_lossy().into_owned())
        } else {
            None
        };
        let mut command =
            crate::starts::resolve::command_for_binary(found.as_deref().unwrap_or(program));
        // What a run of Misty's own uses is nothing for it.
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("MISTY_") {
                command.env_remove(name);
            }
        }
        command
            .args(rest)
            .envs(crate::starts::config::support::child_env())
            .envs(env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // It may hold anything, keys too.
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000);
        if let Some(folder) = folder {
            command.current_dir(folder);
        } else if let Some(home) = dirs::home_dir() {
            command.current_dir(home);
        }
        let failed =
            |why: &str| Trouble::Refused(format!("Its program couldn't be started: {why}."));
        let mut child = command.spawn().map_err(|error| {
            failed(match error.kind() {
                std::io::ErrorKind::NotFound => "it isn't on this computer",
                std::io::ErrorKind::PermissionDenied => "this computer doesn't allow it",
                _ => "something went wrong",
            })
        })?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(failed("it can't be spoken to"));
        };
        Ok(Self {
            child,
            input,
            output,
            kept: Vec::new(),
        })
    }

    async fn write(&mut self, message: &Value) -> Result<(), Trouble> {
        let gone = |_| Trouble::Lost("Its program has stopped.".to_owned());
        let line = format!("{message}\n");
        self.input.write_all(line.as_bytes()).await.map_err(gone)?;
        self.input.flush().await.map_err(gone)
    }

    /// The next whole line. Stopped halfway, it goes on where it was.
    async fn read(&mut self) -> Result<Value, Trouble> {
        loop {
            while let Some(end) = self.kept.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.kept.drain(..=end).collect();
                // Some programs also print other lines there.
                if let Ok(message) = serde_json::from_slice(&line) {
                    return Ok(message);
                }
            }
            if self.kept.len() > MOST_BYTES {
                return Err(Trouble::Lost(TOO_LONG.to_owned()));
            }
            let mut part = [0_u8; 16 * 1024];
            match self.output.read(&mut part).await {
                Ok(0) | Err(_) => {
                    return Err(Trouble::Lost("Its program has stopped.".to_owned()));
                }
                Ok(read) => self.kept.extend_from_slice(&part[..read]),
            }
        }
    }
}

/// The next whole event in what was read: its name, and what it says.
fn take_event(kept: &mut Vec<u8>) -> Option<(String, String)> {
    let end = (0..kept.len()).find_map(|at| {
        let rest = &kept[at..];
        if rest.starts_with(b"\n\n") {
            Some(at + 2)
        } else if rest.starts_with(b"\n\r\n") {
            Some(at + 3)
        } else {
            None
        }
    })?;
    let event: Vec<u8> = kept.drain(..end).collect();
    let event = String::from_utf8_lossy(&event);
    let (mut name, mut says) = (String::new(), Vec::new());
    for line in event.lines() {
        if let Some(rest) = line.strip_prefix("event:") {
            name = rest.trim().to_owned();
        } else if let Some(rest) = line.strip_prefix("data:") {
            says.push(rest.strip_prefix(' ').unwrap_or(rest));
        }
    }
    Some((name, says.join("\n")))
}

impl Events {
    async fn next(&mut self) -> Result<(String, String), Trouble> {
        loop {
            if let Some(event) = take_event(&mut self.kept) {
                return Ok(event);
            }
            if self.kept.len() > MOST_BYTES {
                return Err(Trouble::Lost(TOO_LONG.to_owned()));
            }
            match self.from.chunk().await {
                Ok(Some(part)) => self.kept.extend_from_slice(&part),
                _ => {
                    return Err(Trouble::Lost(
                        "It stopped in the middle of its answer.".to_owned(),
                    ))
                }
            }
        }
    }

    async fn answer_to(&mut self, id: i64) -> Result<Value, Trouble> {
        loop {
            let (_, says) = self.next().await?;
            match serde_json::from_str::<Value>(&says) {
                Ok(message) if answers(&message, id) => return Ok(message),
                _ => {}
            }
        }
    }
}

fn answers(message: &Value, id: i64) -> bool {
    message["id"].as_i64() == Some(id)
        && (message.get("result").is_some() || message.get("error").is_some())
}

async fn read_whole(mut from: Response) -> Result<Vec<u8>, Trouble> {
    let mut whole = Vec::new();
    loop {
        match from.chunk().await {
            Ok(Some(part)) => whole.extend_from_slice(&part),
            Ok(None) => return Ok(whole),
            Err(_) => {
                return Err(Trouble::Lost(
                    "It stopped in the middle of its answer.".to_owned(),
                ))
            }
        }
        if whole.len() > MOST_BYTES {
            return Err(Trouble::Lost(TOO_LONG.to_owned()));
        }
    }
}

fn is_this_computer(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

impl Http {
    fn new(url: &str, headers: &[(String, String)]) -> Result<Self, Trouble> {
        use crate::starts::config::proxy;
        let wrong = |why: &str| Trouble::Refused(why.to_owned());
        let url = Url::parse(url).map_err(|_| wrong("Its address isn't one."))?;
        // A key never goes over the network in the open.
        if url.scheme() != "https" && !(url.scheme() == "http" && is_this_computer(&url)) {
            return Err(wrong("Its address has to start with https://."));
        }
        let mut client = crate::host::remote::realtime::http_client();
        let through = proxy::read_settings();
        if is_this_computer(&url) {
            client = client.no_proxy();
        } else if through.enabled {
            let address = proxy::normalized_proxy_url(through.url.as_deref())
                .and_then(|address| reqwest::Proxy::all(address).ok())
                .ok_or_else(|| wrong("The proxy in Settings can't be used."))?;
            let around = proxy::merged_no_proxy_value(&proxy::inherited_no_proxy());
            client = client.proxy(address.no_proxy(reqwest::NoProxy::from_string(&around)));
        }
        Ok(Self {
            client: client
                .build()
                .map_err(|_| wrong("Misty can't use the network right now."))?,
            url,
            headers: headers.to_vec(),
            session: None,
            version: PROTOCOL.to_owned(),
        })
    }

    fn with_headers(&self, mut request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        if let Some(session) = &self.session {
            request = request.header("mcp-session-id", session);
        }
        request.header("mcp-protocol-version", &self.version)
    }

    async fn send(request: reqwest::RequestBuilder) -> Result<Response, Trouble> {
        let answer = request.send().await.map_err(|error| {
            if error.is_connect() || error.is_builder() {
                Trouble::Refused("It can't be reached.".to_owned())
            } else {
                Trouble::Lost("It stopped answering.".to_owned())
            }
        })?;
        match answer.status() {
            status if status.is_success() => Ok(answer),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Trouble::SignIn),
            StatusCode::NOT_FOUND => Err(Trouble::Expired),
            status if status.is_server_error() => Err(Trouble::Lost(format!(
                "It answered with the error {}.",
                status.as_u16()
            ))),
            status => Err(Trouble::Refused(format!(
                "It answered with the error {}.",
                status.as_u16()
            ))),
        }
    }

    async fn post(&self, message: &Value) -> Result<Response, Trouble> {
        let request = self
            .client
            .post(self.url.clone())
            .header(ACCEPT, "application/json, text/event-stream")
            .json(message);
        Self::send(self.with_headers(request)).await
    }

    async fn ask(&mut self, message: &Value, id: i64) -> Result<Value, Trouble> {
        let answer = self.post(message).await?;
        let header = |name: &str| {
            let value = answer.headers().get(name)?;
            value.to_str().ok().map(str::to_owned)
        };
        if let Some(session) = header("mcp-session-id") {
            self.session = Some(session);
        }
        if header(CONTENT_TYPE.as_str()).is_some_and(|kind| kind.starts_with("text/event-stream")) {
            let mut events = Events {
                from: answer,
                kept: Vec::new(),
            };
            return events.answer_to(id).await;
        }
        let whole = read_whole(answer).await?;
        serde_json::from_slice::<Value>(&whole)
            .ok()
            .filter(|message| answers(message, id))
            .ok_or_else(|| Trouble::Lost("Its answer can't be read.".to_owned()))
    }
}

impl Stream {
    async fn open(mut http: Http) -> Result<Self, Trouble> {
        let request = http
            .client
            .get(http.url.clone())
            .header(ACCEPT, "text/event-stream");
        let mut events = Events {
            from: Http::send(http.with_headers(request)).await?,
            kept: Vec::new(),
        };
        loop {
            let (name, says) = events.next().await?;
            if name != "endpoint" {
                continue;
            }
            let to = http.url.join(says.trim()).ok();
            // Its keys go along, so it may not send them anywhere else.
            http.url = to
                .filter(|to| to.origin() == http.url.origin())
                .ok_or_else(|| {
                    Trouble::Refused("It names an address of someone else.".to_owned())
                })?;
            return Ok(Self { http, events });
        }
    }
}

impl Pipe {
    async fn tell(&mut self, message: &Value) -> Result<(), Trouble> {
        match self {
            Self::Program(program) => program.write(message).await,
            Self::Http(http) => http.post(message).await.map(drop),
            Self::Stream(stream) => stream.http.post(message).await.map(drop),
        }
    }

    async fn ask(&mut self, message: &Value, id: i64) -> Result<Value, Trouble> {
        match self {
            Self::Http(http) => http.ask(message, id).await,
            Self::Stream(stream) => {
                stream.http.post(message).await?;
                stream.events.answer_to(id).await
            }
            Self::Program(program) => {
                program.write(message).await?;
                loop {
                    let heard = program.read().await?;
                    if answers(&heard, id) {
                        return Ok(heard);
                    }
                    // It asks something itself. Misty offers nothing but a sign of life.
                    if let (Some(asked), Some(about)) = (heard.get("id"), heard["method"].as_str())
                    {
                        let reply = if about == "ping" {
                            json!({ "jsonrpc": "2.0", "id": asked, "result": {} })
                        } else {
                            let error = json!({ "code": -32601, "message": "Not offered" });
                            json!({ "jsonrpc": "2.0", "id": asked, "error": error })
                        };
                        program.write(&reply).await?;
                    }
                }
            }
        }
    }
}

/// Takes the keys out of a text.
fn without_keys(text: &str, hidden: &[Zeroizing<String>]) -> String {
    hidden
        .iter()
        .filter(|key| key.len() >= SHORTEST_KEY)
        .fold(text.to_owned(), |text, key| {
            text.replace(key.as_str(), "***")
        })
}

fn clean(value: &mut Value, hidden: &[Zeroizing<String>]) {
    match value {
        Value::String(text) => {
            if hidden
                .iter()
                .any(|key| key.len() >= SHORTEST_KEY && text.contains(key.as_str()))
            {
                *text = without_keys(text, hidden);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| clean(item, hidden)),
        Value::Object(parts) => parts.values_mut().for_each(|part| clean(part, hidden)),
        _ => {}
    }
}

impl Client {
    pub(super) async fn open(target: Target) -> Result<Self, Trouble> {
        let Target { how, hidden } = target;
        let opening = async {
            let pipe = match &how {
                How::Program { argv, folder, env } => {
                    Pipe::Program(Program::start(argv, folder.as_deref(), env)?)
                }
                How::Address {
                    url,
                    headers,
                    stream: false,
                } => Pipe::Http(Http::new(url, headers)?),
                How::Address { url, headers, .. } => {
                    Pipe::Stream(Stream::open(Http::new(url, headers)?).await?)
                }
            };
            let mut client = Self {
                pipe,
                hidden,
                next: 0,
                midway: false,
            };
            let hello = json!({
                "protocolVersion": PROTOCOL,
                "capabilities": {},
                "clientInfo": { "name": "Misty", "version": env!("CARGO_PKG_VERSION") },
            });
            let said = client.request("initialize", hello).await?;
            if let (Pipe::Http(http) | Pipe::Stream(Stream { http, .. }), Some(version)) =
                (&mut client.pipe, said["protocolVersion"].as_str())
            {
                http.version = version.to_owned();
            }
            let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
            client.pipe.tell(&ready).await?;
            Ok(client)
        };
        tokio::time::timeout(OPENING, opening)
            .await
            .unwrap_or_else(|_| Err(Trouble::Lost(NO_ANSWER.to_owned())))
    }

    /// Whether it can still be used. A program may have ended by itself since.
    pub(super) fn is_alive(&mut self) -> bool {
        !self.midway
            && match &mut self.pipe {
                Pipe::Program(program) => matches!(program.child.try_wait(), Ok(None)),
                _ => true,
            }
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, Trouble> {
        self.next += 1;
        let id = self.next;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.midway = true;
        let heard = self.pipe.ask(&message, id).await;
        self.midway = matches!(heard, Err(Trouble::Lost(_)));
        let mut heard = heard?;
        clean(&mut heard, &self.hidden);
        if let Some(error) = heard.get("error") {
            let why = error["message"].as_str().unwrap_or("It gave no reason.");
            return Err(Trouble::Refused(crate::engine::redact::clip(why, 2000)));
        }
        Ok(heard["result"].take())
    }

    pub(super) async fn ask(
        &mut self,
        method: &str,
        params: Value,
        most: Duration,
    ) -> Result<Value, Trouble> {
        tokio::time::timeout(most, self.request(method, params))
            .await
            .unwrap_or_else(|_| Err(Trouble::Lost(NO_ANSWER.to_owned())))
    }

    /// Everything of a list that comes in pages, and whether there is more.
    pub(super) async fn all(
        &mut self,
        method: &str,
        list: &str,
        most: Duration,
    ) -> Result<(Vec<Value>, bool), Trouble> {
        let mut rows = Vec::new();
        let mut params = json!({});
        for _ in 0..MOST_PAGES {
            let mut page = self.ask(method, params, most).await?;
            if let Value::Array(more) = page[list].take() {
                rows.extend(more);
            }
            match page["nextCursor"].as_str().filter(|next| !next.is_empty()) {
                Some(next) => params = json!({ "cursor": next }),
                None => return Ok((rows, false)),
            }
        }
        Ok((rows, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_taken_whole() {
        let mut kept =
            b"event: endpoint\r\ndata: /say?x=1\r\n\r\ndata: {\"a\":\ndata: 1}\n\ndata: ha"
                .to_vec();
        assert_eq!(
            take_event(&mut kept),
            Some(("endpoint".to_owned(), "/say?x=1".to_owned()))
        );
        assert_eq!(
            take_event(&mut kept),
            Some((String::new(), "{\"a\":\n1}".to_owned()))
        );
        assert_eq!(take_event(&mut kept), None);
        assert_eq!(kept, b"data: ha");
    }

    #[test]
    fn a_key_is_never_in_what_a_server_says() {
        let hidden = [
            Zeroizing::new("s3cret-key".to_owned()),
            Zeroizing::new("on".to_owned()),
        ];
        let mut said = json!({ "a": ["with s3cret-key inside", 1], "b": { "c": "on" } });
        clean(&mut said, &hidden);
        assert_eq!(
            said,
            json!({ "a": ["with *** inside", 1], "b": { "c": "on" } })
        );
    }

    #[test]
    fn a_key_goes_only_to_a_safe_address() {
        for (address, goes) in [
            ("https://tools.example.com/mcp", true),
            ("http://127.0.0.1:9000/mcp", true),
            ("http://localhost/mcp", true),
            ("http://tools.example.com/mcp", false),
            ("http://localhost.example.com/mcp", false),
            ("file:///etc/passwd", false),
        ] {
            assert_eq!(Http::new(address, &[]).is_ok(), goes, "{address}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_program_is_spoken_to_line_by_line() {
        // It answers the greeting, prints a line that isn't an answer, asks something itself, and then answers.
        let script = r#"
read hello; echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18"}}'
read ready
read asked; echo 'starting up'; echo '{"jsonrpc":"2.0","id":"s1","method":"ping"}'
read pong
case "$pong" in *s1*) echo '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"add","description":"uses top-secret"}]}}';; esac
read more
"#;
        let target = Target {
            how: How::Program {
                argv: vec!["/bin/sh".into(), "-c".into(), script.into()],
                folder: Some("/".into()),
                env: Vec::new(),
            },
            hidden: vec![Zeroizing::new("top-secret".to_owned())],
        };
        let mut client = Client::open(target)
            .await
            .unwrap_or_else(|why| panic!("{why:?}"));
        let (tools, more) = client
            .all("tools/list", "tools", Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(tools, [json!({ "name": "add", "description": "uses ***" })]);
        assert!(!more && client.is_alive());
    }
}

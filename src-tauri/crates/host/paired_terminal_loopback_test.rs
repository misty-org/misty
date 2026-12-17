// Two local WebSocket peers and one disposable Herdr process. The test relay
// supplies fixture session and 2FA metadata in place of a database. Keep the
// envelope limit in sync with misty-server/internal/platform/db/host_control.go.
use super::*;
use futures_util::{SinkExt as _, StreamExt as _};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{tungstenite::Message, MaybeTlsStream, WebSocketStream};

const TARGET: &str = "dev_00000002-0000-4000-8000-000000000000";
const DEVICE: &str = "dev_00000001-0000-4000-8000-000000000000";
const ROUTE_LIMIT: usize = 7_999;
type Socket = WebSocketStream<TcpStream>;

async fn receive<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    socket: &mut WebSocketStream<S>,
) -> Value {
    loop {
        match socket.next().await.expect("closed socket").unwrap() {
            Message::Text(text) => return serde_json::from_str(&text).unwrap(),
            Message::Ping(_) => socket.flush().await.unwrap(),
            _ => {}
        }
    }
}

async fn accept_host(listener: &TcpListener, generation: usize) -> Socket {
    let (mut ticket, peer) = listener.accept().await.unwrap();
    assert!(peer.ip().is_loopback());
    let mut raw = vec![];
    while !raw.ends_with(b"\r\n\r\n") {
        assert!(raw.len() < 8192);
        raw.push(ticket.read_u8().await.unwrap());
    }
    let headers = String::from_utf8(raw).unwrap().to_lowercase();
    assert!(headers.starts_with("post /api/realtime/tickets "));
    assert!(headers.contains("authorization: dpop local-access\r\n"));
    assert!(headers.contains("\r\ndpop: "));
    let mut body = [0; 2];
    ticket.read_exact(&mut body).await.unwrap();
    assert_eq!(&body, b"{}");
    let body = json!({"ticket": format!("local-{generation}")}).to_string();
    let result = format!(
        "HTTP/1.1 201 Created\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    ticket.write_all(result.as_bytes()).await.unwrap();
    ticket.shutdown().await.unwrap();
    let (tcp, peer) = listener.accept().await.unwrap();
    assert!(peer.ip().is_loopback());
    // Tungstenite requires its unboxed handshake response as the error.
    #[allow(clippy::result_large_err)]
    let mut host = tokio_tungstenite::accept_hdr_async(
        tcp,
        |request: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
            assert_eq!(request.uri().path(), "/api/realtime");
            assert_eq!(
                request.uri().query(),
                Some(format!("ticket=local-{generation}&live=1&client=host").as_str())
            );
            assert!(request.headers().contains_key("dpop"));
            Ok(response)
        },
    )
    .await
    .unwrap();
    let ready = json!({"type":"replay","events":[], "connection_id":format!("local-{generation}"),"device_id":TARGET});
    host.send(Message::Text(ready.to_string().into()))
        .await
        .unwrap();
    let hello = receive(&mut host).await;
    assert_eq!(hello["type"], "host.hello");
    assert_eq!(hello["remote_control"], true);
    host
}

struct Relay {
    host: Socket,
    app: WebSocketStream<MaybeTlsStream<TcpStream>>,
    peer: Socket,
    key: ProofKey,
    second_factor: bool,
    stream: String,
    next: u64,
    bytes: Vec<u8>,
    peak: usize,
    replay_bytes: usize,
    available: f64,
    updated: Instant,
    cursor: Option<u64>,
    fragment: Option<(u64, u64)>,
}

impl Relay {
    async fn new(host: Socket, key: ProofKey) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/control", listener.local_addr().unwrap());
        let (client, peer) = tokio::join!(tokio_tungstenite::connect_async(url), async {
            let (stream, addr) = listener.accept().await.unwrap();
            assert!(addr.ip().is_loopback());
            tokio_tungstenite::accept_async(stream).await.unwrap()
        });
        Self {
            host,
            app: client.unwrap().0,
            peer,
            key,
            second_factor: false,
            stream: String::new(),
            next: 1,
            bytes: Vec::new(),
            peak: 0,
            replay_bytes: 0,
            available: 1_048_576.0,
            updated: Instant::now(),
            cursor: None,
            fragment: None,
        }
    }

    async fn read(&mut self) -> Value {
        let frame = receive(&mut self.host).await;
        let stream = frame["stream_id"].as_str().unwrap_or_default();
        let envelope = json!({"k":"stream","to":"fixture-control","from":"fixture-host","id":stream,"f":frame});
        let size = envelope.to_string().len();
        self.peak = self.peak.max(size);
        assert!(
            size <= ROUTE_LIMIT,
            "relay refuses {}-byte {} envelope for {} (limit {})",
            size,
            frame["type"],
            frame["data"]["event"],
            ROUTE_LIMIT
        );
        self.peer
            .send(Message::Text(frame.to_string().into()))
            .await
            .unwrap();
        let message = receive(&mut self.app).await;
        if message["type"] == "host.stream" {
            assert_eq!(
                message["stream_id"], self.stream,
                "data before attach or from an old connection"
            );
            assert_eq!(message["seq"], self.next);
            self.next += 1;
            let data = &message["data"];
            // Reproduce realtime_host_control.go's connection-wide bucket.
            let now = Instant::now();
            let refill = now.duration_since(self.updated).as_secs_f64() * 524_288.0;
            self.updated = now;
            self.available =
                (self.available + refill).min(1_048_576.0) - data.to_string().len() as f64;
            assert!(self.available >= 0.0, "relay burst limit exceeded");
            if matches!(data["event"].as_str(), Some("snapshot" | "output")) {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data["data"].as_str().unwrap())
                    .unwrap();
                assert!(bytes.len() <= 4096);
                let seq = data["terminal_seq"].as_u64().unwrap();
                if let Some(cursor) = self.cursor {
                    assert_eq!(seq, cursor, "non-contiguous terminal bytes");
                }
                if data["event"] == "snapshot" {
                    self.replay_bytes += data.to_string().len();
                    self.cursor = Some(seq);
                    if let Some(parts) = data["parts"].as_u64() {
                        assert!((2..=512).contains(&parts));
                        let part = data["part"].as_u64().unwrap();
                        assert_eq!((part, parts), self.fragment.unwrap_or((0, parts)));
                        assert!(!bytes.is_empty());
                        self.fragment = if part + 1 < parts {
                            assert_eq!(bytes.len(), 4096);
                            Some((part + 1, parts))
                        } else {
                            None
                        };
                    } else {
                        assert!(self.fragment.is_none() && data.get("part").is_none());
                    }
                } else {
                    assert!(self.fragment.is_none(), "output before complete image");
                    assert!(self.cursor.is_some(), "missing image");
                    self.cursor = Some(seq + bytes.len() as u64);
                }
                self.bytes.extend(bytes);
            }
        }
        message
    }

    async fn call(&mut self, op: &str, args: Value) -> Value {
        let request = random_id("req_");
        let proof = self
            .key
            .host_proof(&session::HostRequest {
                request_id: &request,
                target_device_id: TARGET,
                op,
                args: &compact_args(&args),
                issued_at: now_secs(),
            })
            .unwrap();
        let question = json!({"type":"host.request","request_id":request,"target_device_id":TARGET,"op":op,"args":args,"proof":proof});
        self.app
            .send(Message::Text(question.to_string().into()))
            .await
            .unwrap();
        let mut forwarded = receive(&mut self.peer).await;
        assert_eq!(forwarded["target_device_id"], TARGET);
        let claims = session::HostRequest {
            request_id: forwarded["request_id"].as_str().unwrap(),
            target_device_id: TARGET,
            op: forwarded["op"].as_str().unwrap(),
            args: &compact_args(&forwarded["args"]),
            issued_at: now_secs(),
        };
        assert!(claims.args.len() <= 6 * 1024);
        session::verify_host_proof(
            forwarded["proof"].as_str().unwrap(),
            &claims,
            self.key.thumbprint(),
            now_secs(),
        )
        .unwrap();
        forwarded["from_device_id"] = json!(DEVICE);
        forwarded["from_jkt"] = json!(self.key.thumbprint());
        forwarded["two_factor_verified"] = json!(self.second_factor);
        self.host
            .send(Message::Text(forwarded.to_string().into()))
            .await
            .unwrap();
        loop {
            let reply = self.read().await;
            if reply["type"] == "host.answer" {
                assert_eq!(reply["request_id"], request);
                if let Some(stream) = reply["stream_id"].as_str() {
                    self.stream = stream.to_owned();
                    self.next = 1;
                    self.replay_bytes = 0;
                    self.cursor = None;
                    self.fragment = None;
                    self.bytes.clear();
                }
                return reply;
            }
        }
    }

    async fn until(&mut self, marker: &str) {
        while self.fragment.is_some() || !String::from_utf8_lossy(&self.bytes).contains(marker) {
            assert_eq!(self.read().await["type"], "host.stream");
        }
    }
}

struct Stop(Command);
impl Drop for Stop {
    fn drop(&mut self) {
        let _ = self.0.output();
    }
}

#[test]
#[ignore = "two loopback WebSockets and a bundled private Herdr PTY"]
fn paired_herdr_reconnects_over_websockets_and_refuses_a_revoked_device_key() {
    let Some(home) = paired_fixture() else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let (remote, settings, _clients) = device_fixture(&home, &runtime, &origin, "paired-account");
    settings
        .apply(HostSettingsPatch {
            remote_control: Some(true),
            ..Default::default()
        })
        .unwrap();
    let project = tempfile::tempdir_in("/tmp").unwrap();
    let folder = project.path().canonicalize().unwrap();
    remote
        .engines
        .add_test_project("paired-account", folder.clone(), None);
    let device = ProofKey::generate().unwrap();
    remote
        .trust(DEVICE.to_owned(), device.thumbprint().to_owned())
        .unwrap();
    wire_paired_realtime(&remote);
    remote
        .realtime
        .keep(
            format!("{origin}/api"),
            "paired-account".into(),
            "local-access".into(),
            "local-refresh".into(),
        )
        .unwrap();
    remote.realtime.start(runtime.handle());
    runtime.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(30),
            exercise(&listener, &remote, device, &folder),
        )
        .await
        .expect("loopback timed out");
    });
    remote.realtime.end();
}

async fn exercise(
    listener: &TcpListener,
    remote: &Arc<RemoteControl>,
    device: ProofKey,
    folder: &Path,
) {
    let mut relay = Relay::new(accept_host(listener, 1).await, device).await;
    let list = json!({"scope":"personal"});
    assert_eq!(
        relay.call("terminal.list", list.clone()).await["error"]["code"],
        "two_factor_required"
    );
    relay.second_factor = true;
    let inventory = relay.call("terminal.list", list.clone()).await;
    assert_eq!(inventory["result"]["folders"], json!([folder]));
    assert_eq!(inventory["result"]["herdr"], true);
    let open = relay
        .call(
            "terminal.open",
            json!({"scope":"personal","folder":folder,"kind":"herdr","cols":372,"rows":238}),
        )
        .await;
    let id = open["result"]["id"].as_str().expect("no Herdr session");
    assert!(crate::terminals::paired_tui(id));
    let owner = protocol::TuiOwner {
        account: "paired-account".into(),
        profile: id.split_once("herdr-").unwrap().0.to_owned(),
        window_id: "paired".into(),
        space: None,
    };
    let (program, env) = crate::terminals::isolated_tui(&owner, folder);
    let mut stop = Command::new(program);
    stop.current_dir(folder)
        .env_clear()
        .envs(env)
        .args(["server", "stop"]);
    let _guard = Stop(stop);
    let attach = relay
        .call("terminal.attach", json!({"id":id,"snapshot_chunks":true}))
        .await;
    assert_eq!(attach["ok"], true);
    relay.until("\x1b[?1049h").await;
    assert_eq!(
        relay
            .call("terminal.resize", json!({"id":id,"cols":380,"rows":240}))
            .await["ok"],
        true
    );
    // Wait for the first full screen. The alternate-buffer escape
    // arrives before the shell can accept keyboard input.
    while relay.bytes.len() < 1024 {
        relay.read().await;
    }
    // Alternating colors produce a large ANSI image without sending a
    // large input request. The marker depends on the original shell state.
    let stripe = "\\033[31mA\\033[32mB".repeat(36);
    let prompt = format!("token=ALIVE; i=0; while [ $i -lt 210 ]; do for j in 1 2 3 4; do printf '{stripe}'; done; printf '\\033[m%d\\n' \"$i\"; i=$((i+1)); done; printf 'READY_%s\\n' \"$token\"\r");
    assert_eq!(
        relay
            .call("terminal.input", json!({"id":id,"data":prompt}))
            .await["ok"],
        true
    );
    relay.until("READY_ALIVE").await;
    let old = relay.stream.clone();
    relay.host.close(None).await.unwrap();
    relay.host = accept_host(listener, 2).await;
    assert!(lock(&remote.streams).is_empty());
    let inventory = relay.call("terminal.list", list).await;
    assert_eq!(inventory["result"]["terminals"][0]["id"], id);
    // A surviving shell may be listed, but an old viewer must not keep
    // typing or resizing it on the new connection before it reattaches.
    for (op, args) in [
        ("terminal.input", json!({"id":id,"data":"\u{c}"})),
        ("terminal.resize", json!({"id":id,"cols":80,"rows":24})),
    ] {
        assert_eq!(relay.call(op, args).await["error"]["code"], "denied");
    }
    let again = relay
        .call("terminal.attach", json!({"id":id,"snapshot_chunks":true}))
        .await;
    assert_eq!(again["ok"], true);
    assert_ne!(relay.stream, old);
    relay.until("READY_ALIVE").await;
    assert!(
        relay.replay_bytes > 1_048_576,
        "fixture needs to exceed the relay burst"
    );
    let replay = relay.bytes.len();
    let check = "printf 'AGAIN_%s\\n' \"$token\"\r";
    assert_eq!(
        relay
            .call("terminal.input", json!({"id":id,"data":check}))
            .await["ok"],
        true
    );
    relay.until("AGAIN_ALIVE").await;
    let replacement = ProofKey::generate().unwrap();
    remote
        .trust(DEVICE.into(), replacement.thumbprint().into())
        .unwrap();
    remote
        .terminals
        .write(id, b"printf 'AFTER_REVOKE\\n'\r".to_vec())
        .unwrap();
    while relay.read().await["type"] != "host.stream_close" {}
    assert!(!String::from_utf8_lossy(&relay.bytes).contains("AFTER_REVOKE"));
    assert!(lock(&remote.streams).is_empty());
    for op in [
        "terminal.attach",
        "terminal.input",
        "terminal.resize",
        "terminal.close",
    ] {
        assert_eq!(
            relay.call(op, json!({"id":id})).await["error"]["code"],
            "device_key_changed"
        );
    }
    relay.key = replacement;
    assert_eq!(
        relay
            .call("terminal.attach", json!({"id":id,"snapshot_chunks":true}))
            .await["error"]["code"],
        "denied"
    );
    remote.terminals.close(id);
    println!(
        "Loopback replayed {replay} bytes ({} wire bytes), largest envelope {} bytes.",
        relay.replay_bytes, relay.peak
    );
}

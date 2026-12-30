use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use base64::Engine as _;
use futures_util::{SinkExt as _, StreamExt as _};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;

use super::*;
use crate::host::remote::realtime::{lock, MemoryVault};

const ACCOUNT: &str = "acct-1";
const CURRENT: &str = "/v1/me/device-confirmations/current";

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Approve,
    Refuse,
    Expire,
    Gone,
}

/// A server that keeps the rules the host depends on: one key per session, refresh tokens that
/// work once, and a host session that lives only under a live owner session.
struct Server {
    answer: Answer,
    lose_connections: AtomicUsize,
    waits: AtomicUsize,
    owner_key: Mutex<String>,
    host_key: Mutex<String>,
    owner: AtomicUsize,
    owner_alive: AtomicBool,
    host_sessions: AtomicUsize,
    host_alive: AtomicBool,
    refuse_devices: AtomicUsize,
    limit_reached: AtomicBool,
    /// How often the computer must look before it is confirmed. None when the account has no other device.
    looks_to_confirm: Mutex<Option<usize>>,
    refuse_confirming: AtomicBool,
    introduced: Mutex<Vec<serde_json::Value>>,
    known: Mutex<Vec<serde_json::Value>>,
    devices: Mutex<Vec<serde_json::Value>>,
    host_sockets: AtomicUsize,
    logouts: Mutex<Vec<&'static str>>,
}

impl Server {
    fn new(answer: Answer) -> Arc<Self> {
        Arc::new(Self {
            answer,
            lose_connections: AtomicUsize::new(0),
            waits: AtomicUsize::new(0),
            owner_key: Mutex::default(),
            host_key: Mutex::default(),
            owner: AtomicUsize::new(1),
            owner_alive: AtomicBool::new(false),
            host_sessions: AtomicUsize::new(0),
            host_alive: AtomicBool::new(false),
            refuse_devices: AtomicUsize::new(0),
            limit_reached: AtomicBool::new(false),
            looks_to_confirm: Mutex::default(),
            refuse_confirming: AtomicBool::new(false),
            introduced: Mutex::default(),
            known: Mutex::default(),
            devices: Mutex::default(),
            host_sockets: AtomicUsize::new(0),
            logouts: Mutex::default(),
        })
    }

    fn number(&self, of: &AtomicUsize) -> usize {
        of.load(Ordering::SeqCst)
    }

    async fn listen(self: &Arc<Self>) -> url::Url {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = self.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let server = server.clone();
                tokio::spawn(async move {
                    let mut first = [0_u8; 512];
                    let peeked = stream.peek(&mut first).await.unwrap_or(0);
                    let line = String::from_utf8_lossy(&first[..peeked]).into_owned();
                    if line.starts_with("GET /v1/realtime?") {
                        let host = line.lines().next().unwrap_or("").contains("client=host");
                        server.socket(stream, host).await;
                    } else {
                        server.http(stream).await;
                    }
                });
            }
        });
        server_base(&format!("http://{address}"), true).unwrap()
    }

    async fn socket(&self, stream: TcpStream, host: bool) {
        let Ok(mut socket) = tokio_tungstenite::accept_async(stream).await else {
            return;
        };
        let first = serde_json::json!({ "type": "replay", "connection_id": "c-1" });
        let _ = socket.send(Message::Text(first.to_string().into())).await;
        if host {
            self.host_sockets.fetch_add(1, Ordering::SeqCst);
        }
        while let Some(Ok(message)) = socket.next().await {
            let Message::Text(text) = message else {
                continue;
            };
            let frame: serde_json::Value = serde_json::from_str(&text).unwrap();
            let refused =
                |code: &str| serde_json::json!({ "type": "device.refused", "code": code });
            let answer = match frame["type"].as_str() {
                Some("ping") => serde_json::json!({ "type": "pong" }),
                Some("device.hello") if self.limit_reached.load(Ordering::SeqCst) => {
                    refused("device_limit_reached")
                }
                Some("device.hello") => {
                    lock(&self.devices).push(frame);
                    continue;
                }
                _ => continue,
            };
            let _ = socket.send(Message::Text(answer.to_string().into())).await;
        }
    }

    async fn http(&self, mut stream: TcpStream) {
        let Some((line, headers, body)) = request(&mut stream).await else {
            return;
        };
        let bearer = headers.get("authorization").cloned().unwrap_or_default();
        let bearer = bearer.strip_prefix("DPoP ").unwrap_or_default();
        let proof = headers.get("dpop").cloned().unwrap_or_default();
        let key = key_of(&proof);
        let nonce = [
            ("www-authenticate", "DPoP error=\"use_dpop_nonce\""),
            ("dpop-nonce", "n-1"),
        ];
        if claims(&proof)["nonce"] != "n-1" {
            return respond(&mut stream, 401, &nonce, "{}").await;
        }
        let path = line.split(' ').nth(1).unwrap_or("");
        let refresh = format!("owner-refresh-{}", self.number(&self.owner));
        let access = format!("owner-access-{}", self.number(&self.owner));
        let host_refresh = format!("host-refresh-{}", self.number(&self.host_sessions));
        let host_access = format!("host-access-{}", self.number(&self.host_sessions));
        let owner_alive = self.owner_alive.load(Ordering::SeqCst);
        let owns = owner_alive && key == *lock(&self.owner_key);
        let (status, headers, body): (u16, Vec<(&str, String)>, String) = match path {
            "/v1/auth/device" => {
                *lock(&self.owner_key) = key;
                let body = serde_json::json!({
                    "id": "dsi_1", "user_code": "BCDF-GHJK",
                    "verification_url": "misty://device?code=BCDF-GHJK", "expires_in": 600,
                });
                (201, vec![], body.to_string())
            }
            "/v1/auth/device/dsi_1" => {
                assert_eq!(key, *lock(&self.owner_key));
                assert!(headers.contains_key("x-misty-platform"));
                self.waits.fetch_add(1, Ordering::SeqCst);
                if self.number(&self.lose_connections) > 0 {
                    self.lose_connections.fetch_sub(1, Ordering::SeqCst);
                    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\n: keep-alive\n\n";
                    let _ = stream.write_all(head.as_bytes()).await;
                    return;
                }
                match self.answer {
                    Answer::Approve => {
                        self.owner_alive.store(true, Ordering::SeqCst);
                        let tokens = serde_json::json!({ "session_id": "s", "refresh_token": refresh, "access_token": access });
                        (
                            200,
                            vec![],
                            format!(": keep-alive\n\nevent: approved\ndata: {tokens}\n\n"),
                        )
                    }
                    Answer::Refuse => (200, vec![], "event: refused\ndata: {}\n\n".into()),
                    Answer::Expire => (200, vec![], "event: expired\ndata: {}\n\n".into()),
                    Answer::Gone => (404, vec![], "{}".into()),
                }
            }
            CURRENT if owns && bearer == access && line.starts_with("POST") => {
                if self.number(&self.refuse_devices) > 0 {
                    self.refuse_devices.fetch_sub(1, Ordering::SeqCst);
                    let body = serde_json::json!({ "code": "device_mismatch" });
                    return respond(&mut stream, 409, &[], &body.to_string()).await;
                }
                lock(&self.introduced).push(body);
                let body = match *lock(&self.looks_to_confirm) {
                    None | Some(0) => serde_json::json!({ "confirmed": true, "user_id": ACCOUNT }),
                    Some(_) => {
                        serde_json::json!({ "confirmed": false, "user_id": ACCOUNT, "short_code": "WXYZ-2345" })
                    }
                };
                (200, vec![], body.to_string())
            }
            CURRENT if owns && bearer == access => {
                let mut looks = lock(&self.looks_to_confirm);
                let refused = self.refuse_confirming.load(Ordering::SeqCst);
                let confirmed = !lock(&self.introduced).is_empty() && !refused && {
                    *looks = looks.map(|left| left.saturating_sub(1));
                    looks.is_none_or(|left| left == 0)
                };
                let state = if refused { "refused" } else { "pending" };
                let body = serde_json::json!({
                    "confirmed": confirmed, "user_id": ACCOUNT, "confirmation": { "state": state },
                });
                (200, vec![], body.to_string())
            }
            "/v1/me/devices" if owns && bearer == access => (
                200,
                vec![],
                serde_json::json!({ "devices": *lock(&self.known) }).to_string(),
            ),
            "/v1/me"
                if owns
                    && bearer == access
                    && lock(&self.looks_to_confirm).is_none_or(|left| left == 0) =>
            {
                (
                    200,
                    vec![],
                    serde_json::json!({ "id": ACCOUNT, "username": "ada" }).to_string(),
                )
            }
            "/v1/realtime/tickets"
                if (owns && bearer == access)
                    || (self.host_alive.load(Ordering::SeqCst) && bearer == host_access) =>
            {
                (201, vec![], "{\"ticket\":\"t\"}".into())
            }
            "/v1/me/sessions/host" if owns && bearer == access => {
                let proof = body["proof"].as_str().unwrap_or("").to_owned();
                assert_eq!(claims(&proof)["nonce"], "n-1");
                assert_ne!(key_of(&proof), key);
                *lock(&self.host_key) = key_of(&proof);
                let next = self.host_sessions.fetch_add(1, Ordering::SeqCst) + 1;
                self.host_alive.store(true, Ordering::SeqCst);
                let tokens = serde_json::json!({
                    "access_token": format!("host-access-{next}"), "refresh_token": format!("host-refresh-{next}"),
                });
                (201, vec![], tokens.to_string())
            }
            "/v1/auth/refresh" if owns && bearer == refresh => {
                let next = self.owner.fetch_add(1, Ordering::SeqCst) + 1;
                let tokens = vec![
                    ("x-misty-access-token", format!("owner-access-{next}")),
                    ("x-misty-refresh-token", format!("owner-refresh-{next}")),
                ];
                (204, tokens, String::new())
            }
            "/v1/logout" if owns && bearer == refresh => {
                self.owner_alive.store(false, Ordering::SeqCst);
                self.host_alive.store(false, Ordering::SeqCst);
                lock(&self.logouts).push("owner");
                (200, vec![], "{}".into())
            }
            "/v1/logout" if bearer == host_refresh => {
                assert_eq!(key, *lock(&self.host_key));
                self.host_alive.store(false, Ordering::SeqCst);
                lock(&self.logouts).push("host");
                (200, vec![], "{}".into())
            }
            _ => (401, vec![], "{}".into()),
        };
        let headers: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        respond(&mut stream, status, &headers, &body).await;
    }
}

type Asked = (String, HashMap<String, String>, serde_json::Value);

async fn request(stream: &mut TcpStream) -> Option<Asked> {
    let mut raw = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        if let Some(at) = raw.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&raw[..at]).into_owned();
            let mut lines = head.lines();
            let line = lines.next()?.to_owned();
            let headers: HashMap<String, String> = lines
                .filter_map(|line| line.split_once(':'))
                .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
                .collect();
            let length: usize = headers
                .get("content-length")
                .and_then(|length| length.parse().ok())
                .unwrap_or(0);
            if raw.len() >= at + 4 + length {
                let body = serde_json::from_slice(&raw[at + 4..]).unwrap_or_default();
                return Some((line, headers, body));
            }
        }
        let read = stream.read(&mut chunk).await.unwrap_or(0);
        if read == 0 {
            return None;
        }
        raw.extend_from_slice(&chunk[..read]);
    }
}

async fn respond(stream: &mut TcpStream, status: u16, headers: &[(&str, &str)], body: &str) {
    let mut head = format!("HTTP/1.1 {status} x\r\nconnection: close\r\n");
    if status != 204 {
        head.push_str(&format!("content-length: {}\r\n", body.len()));
    }
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    let _ = stream
        .write_all(format!("{head}\r\n{body}").as_bytes())
        .await;
    let _ = stream.shutdown().await;
}

fn part(proof: &str, at: usize) -> serde_json::Value {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(proof.split('.').nth(at).unwrap_or(""))
        .unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn claims(proof: &str) -> serde_json::Value {
    part(proof, 1)
}

fn key_of(proof: &str) -> String {
    part(proof, 0)["jwk"]["x"].as_str().unwrap_or("").to_owned()
}

struct Desk {
    home: tempfile::TempDir,
    vault: Arc<MemoryVault>,
    computer: Computer,
}

fn desk() -> Desk {
    let home = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let opened = vault.clone();
    let computer = Computer {
        home: home.path().to_path_buf(),
        channel: "dev-test".into(),
        open_vault: Box::new(move |_| Ok(opened.clone())),
    };
    Desk {
        home,
        vault,
        computer,
    }
}

impl Desk {
    async fn sign_in(&self, base: &url::Url) -> Result<Record, String> {
        self.computer
            .sign_in(base.clone(), "box", |_| {}, |_| {})
            .await
    }

    fn owner(&self, record: &Record) -> Option<Arc<OwnerSession>> {
        let vault: Arc<dyn Vault> = self.vault.clone();
        OwnerSession::load(&vault, &record.session).unwrap()
    }

    fn nothing_kept(&self) -> bool {
        self.computer.last_record().is_none() && self.vault.is_empty()
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what} didn't happen in time"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_approved_computer_becomes_a_device_and_its_host_connects() {
    let server = Server::new(Answer::Approve);
    let base = server.listen().await;
    let desk = desk();
    let mut code = String::new();
    let record = desk
        .computer
        .sign_in(
            base.clone(),
            "box",
            |started| code = started.code.clone(),
            |_| panic!("the account has no other device"),
        )
        .await
        .unwrap();
    assert_eq!(code, "BCDF-GHJK");
    assert_eq!(
        (record.account.as_str(), record.person.as_str()),
        (ACCOUNT, "ada")
    );
    let hello = lock(&server.devices)[0].clone();
    assert_eq!(hello["device_id"], record.device_id);
    assert_eq!(hello["name"], "box");
    assert_eq!(hello["platform"], std::env::consts::OS);
    let kept = std::fs::read_to_string(desk.computer.record_path()).unwrap();
    assert!(
        !kept.contains("refresh") && !kept.contains("access"),
        "{kept}"
    );
    let paths = desk.computer.paths(&record.session).unwrap();
    assert!(
        !Settings::load(paths.dir.join("settings.json"))
            .kept()
            .remote_control
    );

    let host = Realtime::new(&record.session, desk.vault.clone());
    assert!(host.status().signed_in);
    host.start(&tokio::runtime::Handle::current());
    until("the host's connection", || host.status().connected).await;
    assert_eq!(server.number(&server.host_sockets), 1);
    assert_eq!(host.status().account.as_deref(), Some(ACCOUNT));

    let confirmed = host.sign_out().await;
    assert!(confirmed);
    assert_eq!(*lock(&server.logouts), ["host", "owner"]);
    assert!(!host.status().signed_in);
    assert!(desk.owner(&record).is_none());
}

#[tokio::test]
async fn a_computer_waits_until_a_trusted_device_confirms_it() {
    let server = Server::new(Answer::Approve);
    *lock(&server.looks_to_confirm) = Some(3);
    let base = server.listen().await;
    let desk = desk();
    let mut code = String::new();
    let record = desk
        .computer
        .sign_in(base.clone(), "box", |_| {}, |shown| code = shown.to_owned())
        .await
        .unwrap();
    assert_eq!(code, "WXYZ-2345");
    let first = lock(&server.introduced)[0].clone();
    assert_eq!(first["device_id"], record.device_id);
    assert_ne!(first["user_present_jkt"], first["background_jkt"]);

    // The same computer has the same keys when it signs in again.
    assert!(desk.computer.sign_out().await.unwrap());
    desk.sign_in(&base).await.unwrap();
    assert_eq!(lock(&server.introduced)[1], first);
}

#[tokio::test]
async fn a_computer_that_is_refused_keeps_nothing() {
    let server = Server::new(Answer::Approve);
    *lock(&server.looks_to_confirm) = Some(3);
    server.refuse_confirming.store(true, Ordering::SeqCst);
    let base = server.listen().await;
    let desk = desk();
    let error = desk.sign_in(&base).await.unwrap_err();
    assert!(error.contains("refused"), "{error}");
    assert!(desk.nothing_kept());
}

#[tokio::test]
async fn a_device_controls_the_computer_only_once_its_owner_says_so() {
    let server = Server::new(Answer::Approve);
    let base = server.listen().await;
    let desk = desk();
    let record = desk.sign_in(&base).await.unwrap();
    let device = |id: &str, by: &str| {
        serde_json::json!({
            "id": id, "name": id, "confirmed_at": "2026-12-23T00:00:00Z", "confirmed_by_device_id": by,
            "user_present_jkt": format!("{id}-present"), "background_jkt": format!("{id}-background"),
        })
    };
    let mut waiting = device("dev_waiting", "");
    waiting["confirmed_at"] = serde_json::Value::Null;
    *lock(&server.known) = vec![
        device("dev_mac", ""),
        device(&record.device_id, "dev_phone"),
        device("dev_phone", ""),
        waiting,
    ];
    let (trust, found) = desk.computer.strangers(&record).await.unwrap();
    let names: Vec<&str> = found.iter().map(|device| device.id.as_str()).collect();
    assert_eq!(names, ["dev_phone", "dev_mac"]);
    assert!(found[0].confirmed_us && !found[1].confirmed_us);
    assert!(trust
        .verify_device_key("dev_phone", "dev_phone-background")
        .is_err());

    let phone = found[0].clone();
    trust
        .trust_confirmed_device(
            phone.id,
            phone.user_present_jkt,
            phone.background_jkt,
            "own".into(),
        )
        .unwrap();
    let (trust, found) = desk.computer.strangers(&record).await.unwrap();
    assert_eq!(found.len(), 1);
    assert!(trust
        .verify_device_key("dev_phone", "dev_phone-background")
        .is_ok());
    // Another key under the same id is asked about again.
    lock(&server.known)[2]["user_present_jkt"] = "other".into();
    let (_, found) = desk.computer.strangers(&record).await.unwrap();
    assert_eq!(found.len(), 2);
}

#[test]
fn a_check_code_is_the_one_misty_shows() {
    assert_eq!(
        confirm::check_code("present", "background"),
        "e917 7975 7fb0 559c"
    );
}

#[tokio::test]
async fn a_refused_expired_or_forgotten_code_keeps_nothing() {
    for (answer, words) in [
        (Answer::Refuse, "refused"),
        (Answer::Expire, "expired"),
        (Answer::Gone, "no longer valid"),
    ] {
        let server = Server::new(answer);
        let base = server.listen().await;
        let desk = desk();
        let error = desk.sign_in(&base).await.unwrap_err();
        assert!(error.contains(words), "{error}");
        assert!(desk.nothing_kept());
    }
}

#[tokio::test]
async fn a_lost_connection_is_opened_again() {
    let server = Server::new(Answer::Approve);
    server.lose_connections.store(2, Ordering::SeqCst);
    let base = server.listen().await;
    let desk = desk();
    assert!(desk.sign_in(&base).await.unwrap().signed_in);
    assert_eq!(server.number(&server.waits), 3);
}

#[tokio::test]
async fn a_server_that_cant_be_reached_says_so_without_the_address_of_the_request() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = server_base(&format!("http://{}", listener.local_addr().unwrap()), true).unwrap();
    drop(listener);
    let desk = desk();
    let error = desk.sign_in(&base).await.unwrap_err();
    assert!(error.contains("couldn't reach the server"), "{error}");
    assert!(!error.contains("/v1"), "{error}");
}

#[tokio::test]
async fn a_second_sign_in_needs_a_sign_out_and_the_same_computer_stays_one_device() {
    let server = Server::new(Answer::Approve);
    let base = server.listen().await;
    let desk = desk();
    let first = desk.sign_in(&base).await.unwrap();
    let error = desk.sign_in(&base).await.unwrap_err();
    assert!(error.contains("already signed in"), "{error}");
    assert_eq!(server.number(&server.waits), 1);

    let paths = desk.computer.paths(&first.session).unwrap();
    set_remote_control(&paths, true).unwrap();
    assert!(desk.computer.sign_out().await.unwrap());
    assert_eq!(*lock(&server.logouts), ["owner"]);
    assert!(desk.owner(&first).is_none());
    assert!(
        !Settings::load(paths.dir.join("settings.json"))
            .kept()
            .remote_control
    );
    assert!(desk.computer.sign_out().await.is_err());

    let again = desk.sign_in(&base).await.unwrap();
    assert_eq!(again.device_id, first.device_id);
}

#[tokio::test]
async fn a_running_host_or_misty_itself_keeps_the_terminal_out() {
    let server = Server::new(Answer::Approve);
    let base = server.listen().await;
    let desk = desk();
    let session = misty_core::protocol::paths::session_name(&realtime::origin_of(&base), ACCOUNT);
    let paths = desk.computer.paths(&session).unwrap();
    let held = crate::host::server::try_hold(&paths).unwrap().unwrap();
    let error = desk.sign_in(&base).await.unwrap_err();
    assert!(error.contains("already running"), "{error}");
    assert_eq!(*lock(&server.logouts), ["owner"]);
    drop(held);

    Realtime::new(&session, desk.vault.clone())
        .keep(base.to_string(), ACCOUNT.into(), "a".into(), "r".into())
        .unwrap();
    let error = desk.sign_in(&base).await.unwrap_err();
    assert!(error.contains("app already signed"), "{error}");
    assert!(desk.computer.last_record().is_none());
}

#[tokio::test]
async fn a_device_id_that_is_taken_is_replaced_and_a_full_account_ends_the_sign_in() {
    let server = Server::new(Answer::Approve);
    server.refuse_devices.store(1, Ordering::SeqCst);
    let base = server.listen().await;
    let desk = desk();
    let record = desk.sign_in(&base).await.unwrap();
    assert_eq!(lock(&server.devices)[0]["device_id"], record.device_id);

    let server = Server::new(Answer::Approve);
    server.limit_reached.store(true, Ordering::SeqCst);
    let base = server.listen().await;
    let desk = self::desk();
    let error = desk.sign_in(&base).await.unwrap_err();
    assert!(error.contains("as many devices"), "{error}");
    assert_eq!(*lock(&server.logouts), ["owner"]);
    assert!(desk.computer.last_record().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_owners_session_is_refreshed_kept_and_gives_the_host_a_new_one() {
    let server = Server::new(Answer::Approve);
    let base = server.listen().await;
    let desk = desk();
    let record = desk.sign_in(&base).await.unwrap();
    for expected in ["owner-access-2", "owner-access-3"] {
        let owner = desk.owner(&record).unwrap();
        assert_eq!(owner.refresh().await.unwrap(), expected);
    }

    let host = Realtime::new(&record.session, desk.vault.clone());
    host.start(&tokio::runtime::Handle::current());
    until("the host's connection", || host.status().connected).await;
    assert_eq!(server.number(&server.host_sessions), 1);

    // The server ends only the host's session: its owner's session starts another.
    server.host_alive.store(false, Ordering::SeqCst);
    assert!(host.call("/probe", serde_json::json!({})).await.is_err());
    until("a new host session", || {
        server.number(&server.host_sessions) == 2
    })
    .await;
    until("the host's connection", || host.status().connected).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_computer_signed_out_elsewhere_drops_its_sign_in() {
    let server = Server::new(Answer::Approve);
    let base = server.listen().await;
    let desk = desk();
    let record = desk.sign_in(&base).await.unwrap();
    server.owner_alive.store(false, Ordering::SeqCst);
    let host = Realtime::new(&record.session, desk.vault.clone());
    let told = Arc::new(AtomicBool::new(false));
    let tell = told.clone();
    host.on_owner_ended(Arc::new(move || tell.store(true, Ordering::SeqCst)));
    host.start(&tokio::runtime::Handle::current());
    until("the host hearing of it", || told.load(Ordering::SeqCst)).await;
    until("the end of the sign-in", || !host.status().signed_in).await;
    assert!(desk.owner(&record).is_none());
    assert_eq!(server.number(&server.host_sessions), 0);
    assert!(!desk.computer.sign_out().await.unwrap() || desk.computer.record().is_err());
    assert!(desk.computer.check_signed_out().is_ok());
}

#[tokio::test]
async fn an_unreachable_server_still_lets_the_computer_forget_its_sign_in() {
    let server = Server::new(Answer::Approve);
    let base = server.listen().await;
    let desk = desk();
    let record = desk.sign_in(&base).await.unwrap();
    // The server refuses the sign-out.
    server.owner_alive.store(false, Ordering::SeqCst);
    assert!(!desk.computer.sign_out().await.unwrap());
    assert!(desk.owner(&record).is_none());
    assert!(desk.computer.record().is_err());
}

#[test]
fn only_https_reaches_a_server_except_on_this_computer_while_developing() {
    for (typed, base) in [
        ("https://misty.example", "https://misty.example/v1"),
        ("https://misty.example/v1/", "https://misty.example/v1"),
        (
            "https://misty.example:8443/",
            "https://misty.example:8443/v1",
        ),
    ] {
        assert_eq!(server_base(typed, false).unwrap().as_str(), base);
    }
    for here in [
        "http://localhost:8081",
        "http://a.localhost",
        "http://127.0.0.1:8081/v1",
        "http://[::1]:8081",
        "http://host.docker.internal:8081",
    ] {
        assert!(server_base(here, true).is_ok(), "{here}");
        assert!(server_base(here, false).is_err(), "{here}");
    }
    for wrong in [
        "misty.example",
        "http://misty.example",
        "http://localhost.example",
        "http://192.168.1.4:8081",
        "ftp://localhost",
        "https://ada:pw@misty.example",
        "https://misty.example/?a=b",
        "https://misty.example/#a",
        "https://misty.example/other",
    ] {
        assert!(server_base(wrong, true).is_err(), "{wrong}");
    }
}

#[test]
fn names_and_printed_text_hold_no_control_characters() {
    assert_eq!(check_name("  box ").unwrap(), "box");
    assert!(check_name("  ").is_err());
    assert!(check_name("a\u{1b}[2J").is_err());
    assert!(check_name(&"a".repeat(65)).is_err());
    assert_eq!(shown("a\u{1b}[2J\nb"), "a[2Jb");
    let id = new_device_id().unwrap();
    assert_eq!(id.len(), 40);
    assert!(id.starts_with("dev_") && id.as_bytes()[18] == b'4');
}

fn a_record() -> Record {
    Record {
        server: "https://misty.example".into(),
        account: ACCOUNT.into(),
        person: "ada".into(),
        session: "a-1".into(),
        device_id: "dev_1".into(),
        device_name: "box".into(),
        signed_in: true,
    }
}

#[test]
fn a_project_folder_is_allowed_by_its_real_path_and_removed_again() {
    let desk = desk();
    let home = std::fs::canonicalize(desk.home.path()).unwrap();
    let project = home.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(home.join(".misty/shared")).unwrap();
    std::fs::write(home.join("file"), "").unwrap();
    let record = a_record();
    let named = project.display().to_string();
    assert_eq!(allowed_folders(&home).unwrap(), Vec::<String>::new());
    assert_eq!(allow_folder(&home, &record, &named).unwrap(), named);
    allow_folder(&home, &record, &format!("{named}/")).unwrap();
    assert_eq!(
        allowed_folders(&home).unwrap(),
        std::slice::from_ref(&named)
    );

    for wrong in [
        "-rf".to_owned(),
        String::new(),
        "/".to_owned(),
        home.display().to_string(),
        home.join(".misty").display().to_string(),
        home.join(".misty/shared").display().to_string(),
        home.join("missing").display().to_string(),
        home.join("file").display().to_string(),
        format!("{named}/../project"),
    ] {
        assert!(allow_folder(&home, &record, &wrong).is_err(), "{wrong}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(home.join(".misty"), home.join("innocent")).unwrap();
        let link = home.join("innocent").display().to_string();
        assert!(allow_folder(&home, &record, &link).is_err());
    }

    assert!(remove_folder(&home, &record, &home.join("other").display().to_string()).is_err());
    std::fs::remove_dir(&project).unwrap();
    remove_folder(&home, &record, &named).unwrap();
    assert!(allowed_folders(&home).unwrap().is_empty());
}

#[test]
fn an_environment_file_that_cant_be_read_is_left_alone() {
    let desk = desk();
    let home = desk.home.path();
    let project = home.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let path = crate::host::environment::environment_toml_path_for(home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "schema = 9\n").unwrap();
    assert!(allow_folder(home, &a_record(), &project.display().to_string()).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "schema = 9\n");
}

#[test]
fn a_terminal_may_ask_a_running_host_only_for_its_own_commands() {
    use misty_core::protocol::{ClientMessage, HostSessionRequest};
    let may = crate::host::server::terminal_may;
    let remote = |on| HostSettingsPatch {
        remote_control: Some(on),
        ..Default::default()
    };
    assert!(may(&ClientMessage::HostSession(HostSessionRequest::Status)));
    assert!(may(&ClientMessage::RemoteControlGet));
    assert!(may(&ClientMessage::Settings(remote(true))));
    assert!(may(&ClientMessage::Stop {
        runs: StopRuns::End
    }));
    assert!(!may(&ClientMessage::Settings(HostSettingsPatch {
        notices: Some(false),
        ..remote(true)
    })));
    assert!(!may(&ClientMessage::HostSession(
        HostSessionRequest::Keep {
            api_base: String::new(),
            account: String::new(),
            access: String::new(),
            refresh: String::new(),
        }
    )));
    assert!(!may(&ClientMessage::TerminalList));
    assert!(!may(&ClientMessage::EndRuns));
    assert!(!may(&ClientMessage::EnvironmentGet));
}

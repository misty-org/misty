//! A small stand-in for the server's transfer routes, with one transfer in it. As on the server, its
//! reader leads: a part has arrived once the reader asks for the next one, and the last one once
//! the reader ends the transfer. It can lose a connection where a test asks for it. With another
//! computer behind it, it also passes that one's requests on, and lists both computers.
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use axum::{
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, Method, Uri},
    response::Response,
    Router,
};

pub(super) const TRANSFER: &str = "transfer-0001";

/// Each transfer has its own ID, so that the end of one never reaches the next.
fn transfer_id(made: u32) -> String {
    format!("transfer-{:04}", made.max(1))
}
const LOOK: Duration = Duration::from_millis(3);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fault {
    /// The reader's connection breaks in the middle of the part, and the sender hears of it.
    ReaderLost(u32),
    /// The same, but the server took the part for passed on until the reader asks again.
    ReaderLostLate(u32),
    /// The sender's connection breaks before the part is passed on.
    SenderLost(u32),
    /// The part is passed on, and the answer to the sender is lost.
    AnswerLost(u32),
    /// The part didn't get through in the time a part has.
    TooSlow(u32),
    /// The server is busy once.
    Busy(u32),
    WrongHash,
}

struct Offer {
    id: u64,
    part: u32,
    body: Bytes,
    hash: Option<String>,
}

#[derive(Default)]
struct Inside {
    /// How many transfers were asked for.
    made: u32,
    offered: Option<Offer>,
    /// The offers that didn't get through, and what their sender hears.
    lost: Vec<(u64, u16, &'static str)>,
    /// The offer of the wanted part that was handed to the reader.
    passed: Option<u64>,
    wanted: Option<u32>,
    /// All of the last part was handed over, and then the reader ended the transfer.
    finished: bool,
    done: bool,
    ended: bool,
    faults: Vec<Fault>,
    offers: u64,
    puts: Vec<u32>,
}

/// Another computer: what it answers to an operation and its arguments.
pub(super) type Computer = dyn Fn(&str, serde_json::Value) -> serde_json::Value + Send + Sync;

pub(super) const FAR: &str = "dev_studio";

#[derive(Clone)]
pub(super) struct StandIn {
    far: Option<Arc<Computer>>,
    asked: Arc<Mutex<Vec<(String, serde_json::Value)>>>,
    inside: Arc<Mutex<Inside>>,
    wait: Duration,
    pub(super) base: url::Url,
}

impl StandIn {
    pub(super) async fn start(faults: &[Fault]) -> Self {
        Self::waiting(faults, Duration::from_millis(300)).await
    }

    pub(super) async fn waiting(faults: &[Fault], wait: Duration) -> Self {
        Self::begin(faults, wait, None).await
    }

    pub(super) async fn with_computer(
        far: impl Fn(&str, serde_json::Value) -> serde_json::Value + Send + Sync + 'static,
    ) -> Self {
        Self::begin(&[], Duration::from_millis(300), Some(Arc::new(far))).await
    }

    async fn begin(faults: &[Fault], wait: Duration, far: Option<Arc<Computer>>) -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let stand_in = Self {
            far,
            asked: Arc::default(),
            inside: Arc::new(Mutex::new(Inside {
                faults: faults.to_vec(),
                ..Inside::default()
            })),
            wait,
            base: url::Url::parse(&base).unwrap(),
        };
        let router = Router::new()
            .fallback(handle)
            .layer(DefaultBodyLimit::disable())
            .with_state(stand_in.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        stand_in
    }

    pub(super) fn server(&self, account: &str) -> crate::server_api::Server {
        crate::account::session::sign_in_for_tests(&self.base, account);
        crate::server_api::Server::new(self.base.clone(), account.into()).unwrap()
    }

    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap()
    }

    pub(super) fn ended(&self) -> bool {
        self.inside().ended
    }

    /// The operations the other computer was asked for, in order.
    pub(super) fn asked(&self) -> Vec<(String, serde_json::Value)> {
        self.asked.lock().unwrap().clone()
    }

    /// The parts that were sent, in order, repeats and all.
    pub(super) fn puts(&self) -> Vec<u32> {
        self.inside().puts.clone()
    }

    /// Faults that never came up.
    pub(super) fn faults_left(&self) -> Vec<Fault> {
        self.inside().faults.clone()
    }
}

impl Inside {
    fn fault(&mut self, fault: Fault) -> bool {
        let found = self.faults.iter().position(|one| *one == fault);
        found.map(|index| self.faults.remove(index)).is_some()
    }

    fn arrived(&self, part: u32) -> bool {
        self.wanted
            .is_some_and(|wanted| wanted > part || wanted == part && self.finished && self.done)
    }
}

fn answer(status: u16, code: &str) -> Response {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::json!({ "code": code, "error": code }).to_string(),
        ))
        .unwrap()
}

fn told(value: &serde_json::Value) -> Response {
    Response::builder()
        .status(200)
        .header("content-type", "application/json")
        .body(Body::from(value.to_string()))
        .unwrap()
}

/// The routes that are about computers. None for the rest.
async fn computers(
    stand_in: &StandIn,
    method: &Method,
    path: &str,
    body: &[u8],
) -> Option<Response> {
    use serde_json::{json, Value};
    let far = stand_in.far.clone()?;
    match (method, path) {
        (&Method::GET, "/v1/me/devices") => Some(told(&json!({ "devices": [
            { "id": FAR, "name": "Studio Mac", "platform": "macos", "online": true },
            { "id": "dev_here", "name": "This Mac", "platform": "macos", "online": true },
            { "id": "dev_phone", "name": "iPhone", "platform": "ios", "online": true },
        ] }))),
        (&Method::POST, "/v1/me/files/transfers") => {
            let mut inside = stand_in.inside();
            let faults = std::mem::take(&mut inside.faults);
            *inside = Inside {
                faults,
                made: inside.made + 1,
                ..Inside::default()
            };
            Some(told(&json!({ "id": transfer_id(inside.made) })))
        }
        (&Method::POST, _) => {
            let device = path
                .strip_prefix("/v1/me/computers/")?
                .strip_suffix("/requests")?;
            assert_eq!(device, FAR, "a request went to another computer");
            let body: Value = serde_json::from_slice(body).unwrap();
            assert!(body["proof"].is_string() && body["request_id"].is_string());
            assert!(body["args"].to_string().len() < 12 * 1024);
            let op = body["op"].as_str().unwrap().to_owned();
            let args = body["args"].clone();
            stand_in
                .asked
                .lock()
                .unwrap()
                .push((op.clone(), args.clone()));
            let answer = tokio::task::spawn_blocking(move || far(&op, args));
            Some(told(&answer.await.unwrap()))
        }
        _ => None,
    }
}

fn done() -> Response {
    Response::builder().status(204).body(Body::empty()).unwrap()
}

/// Says it is as long as `whole`, and breaks off in the middle.
fn broken(whole: &Bytes) -> Response {
    let half = whole.slice(..whole.len() / 2);
    let pieces = vec![
        Ok::<_, std::io::Error>(half),
        Err(std::io::ErrorKind::ConnectionReset.into()),
    ];
    Response::builder()
        .status(200)
        .header("content-length", whole.len().max(2))
        .body(Body::from_stream(futures_util::stream::iter(pieces)))
        .unwrap()
}

async fn handle(
    State(stand_in): State<StandIn>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let path = uri.path().to_owned();
    if let Some(answer) = computers(&stand_in, &method, &path, &body).await {
        return answer;
    }
    let whole = format!(
        "/v1/me/files/transfers/{}",
        transfer_id(stand_in.inside().made)
    );
    let mine = path == whole || path.starts_with(&format!("{whole}/"));
    if !mine && path.starts_with("/v1/me/files/transfers/transfer-") {
        let ends = method == Method::DELETE;
        return if ends { done() } else { answer(410, "stopped") };
    }
    if path == whole && method == Method::DELETE {
        let mut inside = stand_in.inside();
        inside.done = true;
        inside.ended = true;
        return done();
    }
    let part = path
        .strip_prefix(&format!("{whole}/parts/"))
        .and_then(|part| part.parse::<u32>().ok());
    match (part, method) {
        (Some(part), Method::PUT) => {
            let hash = headers
                .get("X-Misty-Last")
                .and(headers.get("X-Misty-Hash"))
                .map(|hash| hash.to_str().unwrap().to_owned());
            put(&stand_in, part, body, hash).await
        }
        (Some(part), Method::GET) => get(&stand_in, part).await,
        _ => answer(404, "unknown_transfer"),
    }
}

async fn put(stand_in: &StandIn, part: u32, body: Bytes, hash: Option<String>) -> Response {
    let id = {
        let mut inside = stand_in.inside();
        inside.puts.push(part);
        if inside.fault(Fault::Busy(part)) {
            return answer(503, "busy");
        }
        if inside.fault(Fault::SenderLost(part)) {
            return broken(&Bytes::from_static(b"lost"));
        }
        inside.offers += 1;
        let id = inside.offers;
        inside.offered = Some(Offer {
            id,
            part,
            body,
            hash,
        });
        id
    };
    let started = Instant::now();
    loop {
        {
            let mut inside = stand_in.inside();
            if inside.arrived(part) {
                if inside.fault(Fault::AnswerLost(part)) {
                    return broken(&Bytes::from_static(b"lost"));
                }
                return done();
            }
            if let Some((_, status, code)) = inside.lost.iter().find(|(lost, ..)| *lost == id) {
                return answer(*status, code);
            }
            if inside.ended {
                return answer(410, "stopped");
            }
            if inside.offers != id {
                return answer(409, "retry");
            }
            if started.elapsed() > stand_in.wait {
                inside.offered = None;
                return answer(408, "waiting");
            }
        }
        tokio::time::sleep(LOOK).await;
    }
}

async fn get(stand_in: &StandIn, part: u32) -> Response {
    let started = Instant::now();
    {
        let mut inside = stand_in.inside();
        if inside.wanted != Some(part) {
            inside.wanted = Some(part);
            inside.passed = None;
            inside.finished = false;
        } else if let Some(offer) = inside.passed.take() {
            inside.lost.push((offer, 409, "retry"));
        }
    }
    loop {
        {
            let mut inside = stand_in.inside();
            if inside.ended {
                return answer(410, "stopped");
            }
            if let Some(offer) = inside.offered.take_if(|offer| offer.part == part) {
                if inside.fault(Fault::ReaderLost(part)) {
                    inside.lost.push((offer.id, 409, "retry"));
                    return broken(&offer.body);
                }
                if inside.fault(Fault::TooSlow(part)) {
                    inside.lost.push((offer.id, 408, "too_slow"));
                    return broken(&offer.body);
                }
                inside.passed = Some(offer.id);
                inside.finished = offer.hash.is_some();
                if inside.fault(Fault::ReaderLostLate(part)) {
                    return broken(&offer.body);
                }
                let mut response = Response::builder().status(200);
                if let Some(hash) = offer.hash {
                    let hash = if inside.fault(Fault::WrongHash) {
                        "0".repeat(64)
                    } else {
                        hash
                    };
                    response = response
                        .header("X-Misty-Last", "1")
                        .header("X-Misty-Hash", hash);
                }
                return response.body(Body::from(offer.body)).unwrap();
            }
            if started.elapsed() > stand_in.wait {
                return answer(408, "waiting");
            }
        }
        tokio::time::sleep(LOOK).await;
    }
}

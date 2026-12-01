use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::super::Link;
use super::*;
use crate::server_api::fake_server::{self, Reply};

#[derive(Default)]
struct Heard {
    asked: Mutex<Vec<String>>,
    socket: Mutex<Option<String>>,
    from_misty: Mutex<Vec<String>>,
}

async fn answer_ticket(mut stream: TcpStream, heard: &Heard) {
    let mut request = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let read = stream.read(&mut buffer).await.unwrap();
        request.extend_from_slice(&buffer[..read]);
        let text = String::from_utf8_lossy(&request).into_owned();
        if let Some(end) = text.find("\r\n\r\n") {
            let length = text[..end]
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            if request.len() >= end + 4 + length {
                let line = text.lines().next().unwrap_or("").to_owned();
                heard
                    .asked
                    .lock()
                    .unwrap()
                    .push(format!("{line} {}", &text[end + 4..]));
                break;
            }
        }
        if read == 0 {
            return;
        }
    }
    let body = r#"{"ticket":"t 1"}"#;
    let reply = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(reply.as_bytes()).await.unwrap();
}

async fn talk(stream: TcpStream, heard: &Heard) {
    let callback = |request: &tokio_tungstenite::tungstenite::handshake::server::Request,
                    response| {
        *heard.socket.lock().unwrap() = Some(request.uri().to_string());
        Ok(response)
    };
    let mut socket = tokio_tungstenite::accept_hdr_async(stream, callback)
        .await
        .unwrap();
    for message in [
        Message::Text(r#"{"type":"device.peers","peers":[]}"#.into()),
        Message::Text("not json".into()),
        Message::Binary(vec![1, 2].into()),
        Message::Text(r#"{"type":"hello"}"#.into()),
    ] {
        socket.send(message).await.unwrap();
    }
    while let Some(Ok(message)) = socket.next().await {
        if let Message::Text(text) = message {
            heard.from_misty.lock().unwrap().push(text.to_string());
            break;
        }
    }
    let _ = socket.close(None).await;
}

async fn realtime() -> (url::Url, Arc<Heard>) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = url::Url::parse(&format!("http://{}/v1", listener.local_addr().unwrap())).unwrap();
    let heard = Arc::new(Heard::default());
    let serving = heard.clone();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let heard = serving.clone();
            tokio::spawn(async move {
                let mut start = [0u8; 4];
                let _ = stream.peek(&mut start).await;
                if &start == b"POST" {
                    answer_ticket(stream, &heard).await;
                } else {
                    talk(stream, &heard).await;
                }
            });
        }
    });
    (base, heard)
}

#[test]
fn the_socket_follows_the_server_s_own_scheme_and_path() {
    let secure = url::Url::parse("https://misty.test/api/v1/?old=1").unwrap();
    assert_eq!(
        socket_url(&secure, "a&b").unwrap().as_str(),
        "wss://misty.test/api/v1/realtime?ticket=a%26b&live=1&only=device."
    );
    let plain = url::Url::parse("http://127.0.0.1:8080").unwrap();
    assert_eq!(
        socket_url(&plain, "t").unwrap().as_str(),
        "ws://127.0.0.1:8080/realtime?ticket=t&live=1&only=device."
    );
    assert!(socket_url(&url::Url::parse("ftp://misty.test/v1").unwrap(), "t").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_link_carries_device_messages_both_ways_while_it_is_up() {
    let (base, heard) = realtime().await;
    crate::account::session::sign_in_for_tests(&base, "ada");
    let server = Server::new(base, "ada".into()).unwrap();
    let link = Arc::new(NativeLink::default());
    assert!(!link.send(json!({ "type": "early" })));

    let ups = AtomicUsize::new(0);
    let up_now = tokio::sync::Notify::new();
    let messages = Mutex::new(Vec::new());
    let up = || {
        ups.fetch_add(1, Ordering::SeqCst);
        up_now.notify_one();
    };
    let hear = |message: &Value| messages.lock().unwrap().push(message.clone());
    let sending = async {
        up_now.notified().await;
        assert!(link.send(json!({ "type": "device.offer", "to": "mac-2" })));
    };
    let (connected, ()) = tokio::join!(connect_once(&server, &link, &up, &hear), sending);

    assert!(connected);
    assert_eq!(ups.load(Ordering::SeqCst), 1);
    assert!(!link.send(json!({ "type": "late" })));
    assert_eq!(
        *messages.lock().unwrap(),
        [
            json!({ "type": "device.peers", "peers": [] }),
            json!({ "type": "hello" })
        ]
    );
    assert_eq!(
        heard.asked.lock().unwrap().as_slice(),
        [r#"POST /v1/realtime/tickets HTTP/1.1 {"after":-1}"#]
    );
    assert_eq!(
        heard.socket.lock().unwrap().as_deref(),
        Some("/v1/realtime?ticket=t+1&live=1&only=device.")
    );
    let sent: Vec<Value> = heard
        .from_misty
        .lock()
        .unwrap()
        .iter()
        .map(|text| serde_json::from_str(text).unwrap())
        .collect();
    assert_eq!(sent, [json!({ "type": "device.offer", "to": "mac-2" })]);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_ticket_means_no_link() {
    let fake = fake_server::start(|seen, _| {
        if seen.path == "/v1/realtime/tickets" {
            Reply::json(200, json!({}))
        } else {
            Reply::json(500, json!({}))
        }
    })
    .await;
    let server = fake.signed_in("ada");
    let link = Arc::new(NativeLink::default());
    let ups = AtomicUsize::new(0);
    let up = || {
        ups.fetch_add(1, Ordering::SeqCst);
    };
    assert!(!connect_once(&server, &link, &up, &|_| {}).await);
    assert_eq!(ups.load(Ordering::SeqCst), 0);
    assert!(!link.send(json!({})));

    let refused = fake_server::start(|_, _| Reply::json(503, json!({}))).await;
    let server = refused.signed_in("ada");
    assert!(!connect_once(&server, &link, &up, &|_| {}).await);
    assert_eq!(refused.seen().len(), 1);
}

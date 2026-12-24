use super::*;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn request(feature: &str, file: &str) -> Question {
    Question {
        feature: feature.into(),
        model: "maker/model".into(),
        file_path: file.into(),
        system_prompt: "system".into(),
        user_prompt: "user".into(),
        max_tokens: None,
        temperature: None,
    }
}

async fn read_request(stream: &mut TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        let read = stream.read(&mut chunk).await.unwrap();
        bytes.extend_from_slice(&chunk[..read]);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|length| length.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            if body.len() >= length {
                return text;
            }
        }
        assert!(read > 0, "the request ended early");
    }
}

/// Answers one request on this computer and gives back what was asked.
async fn serve(reply: Value) -> (String, tokio::task::JoinHandle<String>) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let asked = read_request(&mut stream).await;
        let body = reply.to_string();
        let head = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(body.as_bytes()).await.unwrap();
        asked
    });
    (base, asked)
}

fn reply(text: &str, finish: &str) -> Value {
    json!({
        "model": "maker/model",
        "choices": [{ "message": { "content": text }, "finish_reason": finish }]
    })
}

#[tokio::test]
async fn asks_for_no_data_collection_and_keeps_the_reply_as_it_is() {
    let (base, asked) = serve(reply("  indented\n", "stop")).await;
    let answer = complete(&base, "test-key", &request("inlineEdit", "src/a.ts"))
        .await
        .unwrap();
    assert_eq!(answer.text, "  indented\n");
    assert!(!answer.truncated);
    let asked = asked.await.unwrap();
    assert!(asked.starts_with("POST /chat/completions"));
    let sent: Value = serde_json::from_str(asked.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(
        sent["provider"],
        json!({ "data_collection": "deny", "zdr": true })
    );
}

#[test]
fn an_inline_edit_refuses_a_reply_that_is_empty_or_cut_short() {
    let read = |body: Value, autocomplete| read_reply(&body, "m", autocomplete);
    assert!(read(reply("half", "length"), false).is_err());
    assert!(read(reply(" \n", "stop"), false).is_err());
    assert!(read(reply("x", "content_filter"), false).is_err());
    assert!(read(reply("x", "error"), false).is_err());
    assert!(read(json!({ "error": { "message": "no" } }), true).is_err());
    assert!(read(json!({}), false).is_err());
    assert!(read(reply("half", "length"), true).unwrap().truncated);
}

#[tokio::test]
async fn stopping_closes_the_connection() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let closed = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        read_request(&mut stream).await;
        stop_request("window\none".into());
        // Never answers. The connection ends only because the other side let go of it.
        let mut rest = [0; 16];
        matches!(
            tokio::time::timeout(Duration::from_secs(10), stream.read(&mut rest)).await,
            Ok(Ok(0) | Err(_))
        )
    });
    let asked = request("autocomplete", "src/a.ts");
    let answer = stoppable(Some("window\none".into()), complete(&base, "k", &asked)).await;
    assert_eq!(answer.unwrap_err(), STOPPED);
    assert!(closed.await.unwrap());
}

#[tokio::test]
async fn a_request_stopped_before_it_starts_never_runs() {
    stop_request("window\nearly".into());
    let answer = stoppable(Some("window\nearly".into()), async {
        panic!("this must not run");
        #[allow(unreachable_code)]
        Ok(())
    })
    .await;
    assert_eq!(answer.unwrap_err(), STOPPED);
}

#[tokio::test]
async fn secret_files_are_refused_before_anything_is_sent() {
    let secret = request("inlineEdit", "app/.env.local");
    // Nothing listens there, so an answer about the file means that nothing was sent.
    let answer = complete("http://127.0.0.1:1", "k", &secret).await;
    assert_eq!(answer.unwrap_err(), SECRET_FILE);
    assert!(check(&request("inlineEdit", "src/a.ts")).is_ok());
}

#[tokio::test]
async fn models_are_asked_for_with_the_key() {
    let (base, asked) = serve(json!({ "data": [{ "id": "a/b", "name": "B" }, {}] })).await;
    let found = models(&base, "test-key").await.unwrap();
    assert_eq!(found.len(), 1);
    assert!(asked
        .await
        .unwrap()
        .to_ascii_lowercase()
        .contains("authorization: bearer test-key"));
}

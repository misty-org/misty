use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

use super::*;

#[tokio::test]
async fn lines_arrive_in_the_order_they_were_sent() {
    let (ours, theirs) = tokio::io::duplex(16);
    let writer = Arc::new(LineWriter::new("The agent"));
    writer.open(Box::new(ours));
    // Nobody waits for the lines, and the pipe is far too small for them all.
    for number in 0..200 {
        drop(writer.send(json!(number)));
    }
    writer.close();
    let mut lines = BufReader::new(theirs).lines();
    for number in 0..200 {
        let line = lines.next_line().await.unwrap();
        assert_eq!(line, Some(number.to_string()));
    }
    assert_eq!(lines.next_line().await.unwrap(), None);
    assert_eq!(
        writer.send(json!(1)).await,
        Err("The agent is not running.".to_owned())
    );
}

/// An agent that never reads what it is told.
struct Stuck;

impl AsyncWrite for Stuck {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Poll::Pending
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Pending
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Pending
    }
}

#[tokio::test]
async fn giving_up_frees_whoever_waits_for_an_agent_that_stopped_reading() {
    let writer = LineWriter::new("The agent");
    writer.open(Box::new(Stuck));
    let waiting = tokio::spawn(writer.send(json!({ "text": "hello" })));
    tokio::task::yield_now().await;
    writer.abandon();
    let told = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("still waiting")
        .unwrap();
    assert!(told.is_err());
}

#[tokio::test]
async fn closing_ends_the_input_of_the_agent() {
    let (ours, mut theirs) = tokio::io::duplex(64);
    let writer = LineWriter::new("The agent");
    writer.open(Box::new(ours));
    assert_eq!(writer.send(json!("last")).await, Ok(()));
    writer.close();
    let mut all = String::new();
    theirs.read_to_string(&mut all).await.unwrap();
    assert_eq!(all, "\"last\"\n");
}

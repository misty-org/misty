//! Sends what is too large for one frame of the relay in pieces, and paces what a stream sends.
//! The other device puts the pieces back together in `@misty/work/host/host_pieces`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};

use super::paired_stream::MAX_DATA;
use super::{lock, random_id, ActiveStream, RemoteControl, StreamKind};

const PIECE: usize = 4096;
const QUEUE_KIB: usize = 8 * 1024;

/// The relay writes the frame again and spells these characters out as six.
fn relayed_len(text: &str) -> usize {
    let spelled_out = text
        .chars()
        .filter(|c| matches!(c, '<' | '>' | '&' | '\u{2028}' | '\u{2029}'))
        .count();
    text.len() + 5 * spelled_out
}

pub(super) fn fits(value: &Value) -> bool {
    relayed_len(&value.to_string()) <= MAX_DATA
}

/// What to answer with, and what to send first on the stream when the result is too large for the answer.
pub(super) fn whole_or_first(result: Value) -> (Value, Option<Value>) {
    if fits(&result) {
        (result, None)
    } else {
        (json!({ "in_pieces": true }), Some(result))
    }
}

fn frames(value: Value) -> Vec<Value> {
    let text = value.to_string();
    if relayed_len(&text) <= MAX_DATA {
        return vec![value];
    }
    let pieces = text.len().div_ceil(PIECE);
    text.as_bytes()
        .chunks(PIECE)
        .enumerate()
        .map(|(piece, bytes)| json!({ "piece": piece, "pieces": pieces, "data": STANDARD.encode(bytes) }))
        .collect()
}

/// What waits to be sent on one stream. It is bounded, so a slow device never makes this computer hold more and more.
#[derive(Clone)]
pub(super) struct StreamQueue {
    items: tokio::sync::mpsc::UnboundedSender<(Value, tokio::sync::OwnedSemaphorePermit)>,
    free: Arc<tokio::sync::Semaphore>,
    pub(super) overflow: Arc<AtomicBool>,
}

pub(super) type StreamItems =
    tokio::sync::mpsc::UnboundedReceiver<(Value, tokio::sync::OwnedSemaphorePermit)>;

impl StreamQueue {
    pub(super) fn new() -> (Self, StreamItems) {
        let (items, waiting) = tokio::sync::mpsc::unbounded_channel();
        let queue = Self {
            items,
            free: Arc::new(tokio::sync::Semaphore::new(QUEUE_KIB)),
            overflow: Arc::default(),
        };
        (queue, waiting)
    }

    /// Adds an item, or marks the stream as too far behind. It is then closed, and the device asks again.
    pub(super) fn push(&self, value: Value) {
        if self.overflow.load(Ordering::Acquire) {
            return;
        }
        let kib = value.to_string().len().div_ceil(1024).max(1);
        let permit = u32::try_from(kib)
            .ok()
            .and_then(|kib| self.free.clone().try_acquire_many_owned(kib).ok());
        match permit {
            Some(permit) => {
                let _ = self.items.send((value, permit));
            }
            None => self.overflow.store(true, Ordering::Release),
        }
    }
}

impl RemoteControl {
    /// Sends one value in as many frames as it needs, or says that the stream can't go on.
    pub(super) async fn send_value(
        &self,
        stream_id: &str,
        seq: &mut u64,
        overflow: &AtomicBool,
        value: Value,
    ) -> bool {
        for frame in frames(value) {
            let size = frame.to_string().len();
            let keeps_up = || !overflow.load(Ordering::Acquire);
            if !self.frame_ready(stream_id, size, keeps_up).await {
                return false;
            }
            self.emit_stream(stream_id, *seq, frame);
            *seq += 1;
        }
        true
    }

    /// Sends `first` and then what comes in, in order, until the stream closes.
    pub(super) fn drain_stream(
        self: &Arc<Self>,
        stream_id: String,
        overflow: Arc<AtomicBool>,
        first: Option<Value>,
        mut items: Option<StreamItems>,
    ) {
        let control = Arc::downgrade(self);
        self.runtime.spawn(async move {
            let mut seq = 1;
            let mut next = first.map(|value| (value, None));
            loop {
                let (value, _permit) = match (next.take(), &mut items) {
                    (Some(next), _) => next,
                    (None, Some(items)) => match items.recv().await {
                        Some((value, permit)) => (value, Some(permit)),
                        None => return,
                    },
                    (None, None) => break,
                };
                let Some(host) = control.upgrade() else {
                    return;
                };
                if !host
                    .send_value(&stream_id, &mut seq, &overflow, value)
                    .await
                {
                    return;
                }
            }
            if let Some(host) = control.upgrade() {
                host.emit_stream_close(&stream_id);
                host.close_stream(&stream_id);
            }
        });
    }

    /// Answers with a result of any size.
    pub(super) fn reply_ok(self: &Arc<Self>, request_id: &str, result: Value) {
        let (answer, first) = whole_or_first(result);
        if first.is_none() {
            self.reply_small(request_id, answer);
            return;
        }
        let stream_id = random_id("str_");
        lock(&self.streams).insert(
            stream_id.clone(),
            ActiveStream {
                virtual_client: 0,
                kind: StreamKind::Reply,
            },
        );
        self.reply_ok_stream(request_id, answer, &stream_id);
        self.drain_stream(stream_id, Arc::default(), first, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(frames: &[Value]) -> Value {
        let mut text = Vec::new();
        for (index, frame) in frames.iter().enumerate() {
            assert_eq!(frame["piece"], index);
            assert_eq!(frame["pieces"], frames.len());
            text.extend(STANDARD.decode(frame["data"].as_str().unwrap()).unwrap());
        }
        serde_json::from_slice(&text).unwrap()
    }

    #[test]
    fn what_fits_is_sent_whole() {
        let value = json!({ "text": "x".repeat(6000) });
        assert_eq!(frames(value.clone()), vec![value]);
    }

    #[test]
    fn large_values_come_back_the_same_and_every_piece_fits() {
        for text in [
            "é".repeat(90_000),
            "x".repeat(MAX_DATA),
            "<a>&".repeat(1_000),
        ] {
            let value = json!({ "text": text });
            let sent = frames(value.clone());
            assert!(sent[0]["pieces"].is_u64());
            assert!(sent.iter().all(fits));
            assert_eq!(joined(&sent), value);
        }
    }

    #[test]
    fn a_device_that_falls_behind_is_cut_off_instead_of_filling_memory() {
        let (queue, mut items) = StreamQueue::new();
        for _ in 0..=8 {
            queue.push(json!("x".repeat(1024 * 1024)));
        }
        assert!(queue.overflow.load(Ordering::Acquire));
        let mut kept = 0;
        while items.try_recv().is_ok() {
            kept += 1;
        }
        assert_eq!(kept, 7);
    }
}

//! Negotiated desktop replay. The relay limits the entire routed JSON envelope
//! to 7,999 bytes and meters data across all streams on one host connection.
use super::{
    lock, paired_terminal::Viewer, random_id, terminal_payload, ActiveStream, DispatchOutcome,
    RemoteControl, StreamKind,
};
use crate::host::projects::project_folders::Refusal;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use misty_core::protocol::HostEvent;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CHUNK: usize = 4096;
const QUEUE_KIB: usize = 4096;
// Leave space for the stream ids, routing metadata and JSON envelope.
pub(super) const MAX_DATA: usize = 6400;
// Keep headroom for clock jitter and other streams below the relay's
// 1 MiB burst and 512 KiB/sec refill. See realtime_host_control.go.
const BYTES_PER_SEC: f64 = 384.0 * 1024.0;

pub(super) struct Budget {
    available: f64,
    updated: Instant,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            available: BYTES_PER_SEC,
            updated: Instant::now(),
        }
    }
}

impl Budget {
    fn wait(&mut self, size: usize, now: Instant) -> Option<Duration> {
        let elapsed = now.duration_since(self.updated).as_secs_f64();
        self.available = (self.available + elapsed * BYTES_PER_SEC).min(BYTES_PER_SEC);
        self.updated = now;
        if self.available >= size as f64 {
            self.available -= size as f64;
            None
        } else {
            let seconds = (size as f64 - self.available) / BYTES_PER_SEC;
            Some(Duration::from_secs_f64(seconds).max(Duration::from_millis(1)))
        }
    }
}

fn frames(event: HostEvent) -> Vec<(Value, bool)> {
    let (id, seq, bytes, snapshot) = match event {
        HostEvent::TerminalSnapshot { id, seq, ansi } if ansi.len() > CHUNK => {
            (id, seq, ansi, true)
        }
        HostEvent::TerminalOutput { id, seq, bytes } if bytes.len() > CHUNK => {
            (id, seq, bytes, false)
        }
        other => return terminal_payload(other).into_iter().collect(),
    };
    let parts = bytes.len().div_ceil(CHUNK);
    bytes
        .chunks(CHUNK)
        .enumerate()
        .map(|(part, bytes)| {
            let data = STANDARD.encode(bytes);
            let payload = if snapshot {
                // The entire image describes one cursor. Only reset the display
                // once the client has all independently decodable parts.
                json!({
                    "event": "snapshot", "id": id, "terminal_seq": seq,
                    "part": part, "parts": parts, "data": data,
                })
            } else {
                let start = seq + (part * CHUNK) as u64;
                json!({"event":"output","id":id,"terminal_seq":start,"data":data})
            };
            (payload, false)
        })
        .collect()
}

impl RemoteControl {
    /// Waits until the relay can take a frame. `keeps_up` says whether the stream may still go on.
    pub(super) async fn frame_ready(
        &self,
        stream: &str,
        size: usize,
        keeps_up: impl Fn() -> bool,
    ) -> bool {
        loop {
            if !lock(&self.streams).contains_key(stream) {
                return false;
            }
            // The account, root or key can change while a large image is
            // queued or rate-limited. Recheck after each wait.
            if size > MAX_DATA || !keeps_up() {
                self.close_stream(stream);
                self.emit_stream_close(stream);
                return false;
            }
            // Only the relay meters what it carries.
            if self.over_bridge(stream) {
                return true;
            }
            let wait = lock(&self.paired_budget).wait(size, Instant::now());
            let Some(wait) = wait else { return true };
            tokio::time::sleep(wait).await;
        }
    }

    fn register_terminal_stream(
        &self,
        stream_id: &str,
        virtual_client: u64,
        terminal_id: &str,
        since_seq: Option<u64>,
    ) -> Result<Value, Refusal> {
        let attached = match self.over_ssh(terminal_id) {
            Some(ssh) => ssh
                .attach_terminal(virtual_client, terminal_id)
                .map_err(|(_, why)| misty_core::protocol::HostError::NotFound(why)),
            None => self
                .terminals
                .attach(virtual_client, terminal_id, since_seq),
        };
        let info = match attached {
            Ok(info) => info,
            Err(err) => {
                self.clients.remove_sink(virtual_client);
                return Err(("not_found", err.to_string()));
            }
        };
        lock(&self.streams).insert(
            stream_id.to_owned(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::Terminal {
                    terminal_id: terminal_id.to_owned(),
                },
            },
        );
        Ok(json!({
            "id": info.id,
            "title": info.title,
            "folder": info.folder.to_string_lossy(),
            "seq": info.seq,
            "running": info.running,
        }))
    }

    pub(super) fn start_paired_stream(
        self: &Arc<Self>,
        terminal_id: &str,
        since_seq: Option<u64>,
        viewer: Viewer,
    ) -> Result<DispatchOutcome, Refusal> {
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        // Never block a PTY callback on network pacing or let a slow viewer
        // accumulate unbounded output. Close on overflow so attach can replay.
        // PTY reads vary from a few bytes to 64 KiB. Bound the queued
        // data too, while allowing one complete busy screen to repaint.
        let free = Arc::new(tokio::sync::Semaphore::new(QUEUE_KIB));
        let (tx, mut rx) = tokio::sync::mpsc::channel(QUEUE_KIB);
        let overflow = Arc::new(AtomicBool::new(false));
        let full = overflow.clone();
        self.clients.insert_sink(
            virtual_client,
            Arc::new(move |event| {
                if full.load(Ordering::Acquire) {
                    return;
                }
                let size = match &event {
                    HostEvent::TerminalSnapshot { ansi, .. } => ansi.len(),
                    HostEvent::TerminalOutput { bytes, .. } => bytes.len(),
                    _ => MAX_DATA,
                };
                let weight = size.div_ceil(1024).max(1) as u32;
                let Ok(permit) = free.clone().try_acquire_many_owned(weight) else {
                    full.store(true, Ordering::Release);
                    return;
                };
                if tx.try_send((event, permit)).is_err() {
                    full.store(true, Ordering::Release);
                }
            }),
        );
        let result =
            self.register_terminal_stream(&stream_id, virtual_client, terminal_id, since_seq)?;
        let control = Arc::downgrade(self);
        let runtime = self.runtime.clone();
        let sid = stream_id.clone();
        Ok(DispatchOutcome::Stream {
            result,
            stream_id,
            // Only start draining the ordered queue after the attach answer.
            flush: Box::new(move || {
                runtime.spawn(async move {
                    let mut seq = 1;
                    while let Some((event, _permit)) = rx.recv().await {
                        let Some(host) = control.upgrade() else {
                            return;
                        };
                        for (payload, done) in frames(event) {
                            let size = payload.to_string().len();
                            let keeps_up =
                                || !overflow.load(Ordering::Acquire) && viewer.active(&host);
                            if !host.frame_ready(&sid, size, keeps_up).await {
                                return;
                            }
                            host.emit_stream(&sid, seq, payload);
                            seq += 1;
                            if done {
                                host.emit_stream_close(&sid);
                                host.close_stream(&sid);
                                return;
                            }
                        }
                    }
                });
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maximum_replay_fits_the_relay_envelope_and_shared_rate_limit() {
        // Model the relay's token bucket independently at each virtual send
        // time. The protocol limit is a little larger than a real VT image.
        let id = format!("paired-{}-{}", "a".repeat(32), "f".repeat(32));
        let ansi = vec![0x80; misty_core::protocol::wire::MAX_FRAME];
        let image = frames(HostEvent::TerminalSnapshot {
            id: id.clone(),
            seq: 473,
            ansi: ansi.clone(),
        });
        let mut budget = Budget::default();
        let start = budget.updated;
        let mut now = start;
        let mut credit = 1_048_576_f64;
        let mut replay = Vec::new();
        assert_eq!(image.len(), 512);
        for (index, (data, done)) in image.into_iter().enumerate() {
            assert!(!done);
            assert_eq!(data["part"], index);
            assert_eq!(data["parts"], 512);
            assert_eq!(data["terminal_seq"], 473);
            assert_eq!(data["event"], "snapshot");
            assert_eq!(data["id"], id);
            replay.extend(STANDARD.decode(data["data"].as_str().unwrap()).unwrap());
            let bytes = data.to_string().len();
            assert!(bytes <= MAX_DATA);
            let frame =
                json!({"type":"host.stream","stream_id":"s".repeat(36),"seq":u64::MAX,"data":data});
            let envelope = json!({"k":"stream","from":"f".repeat(128),"to":"t".repeat(128),"id":"s".repeat(36),"f":frame});
            assert!(envelope.to_string().len() <= 7999);
            while let Some(wait) = budget.wait(bytes, now) {
                now += wait;
                credit = (credit + wait.as_secs_f64() * 524_288.0).min(1_048_576.0);
            }
            assert!(credit >= bytes as f64, "relay rate limit exceeded");
            credit -= bytes as f64;
        }
        assert_eq!(replay, ansi);
        assert!((5..12).contains(&now.duration_since(start).as_secs()));
    }

    #[test]
    fn output_continues_at_raw_byte_offsets_and_short_snapshots_keep_their_shape() {
        let id = "paired-test".to_owned();
        let seq = 711;
        for size in [0, CHUNK, CHUNK + 1, 64 * 1024] {
            let bytes: Vec<_> = (0..size).map(|n| n as u8).collect();
            let event = HostEvent::TerminalSnapshot {
                id: id.clone(),
                seq,
                ansi: bytes.clone(),
            };
            if size <= CHUNK {
                assert_eq!(
                    frames(event.clone()),
                    vec![terminal_payload(event).unwrap()]
                );
            }
            let mut replay = Vec::new();
            for (data, done) in frames(HostEvent::TerminalOutput {
                id: id.clone(),
                seq,
                bytes: bytes.clone(),
            }) {
                assert!(!done);
                assert_eq!(data["terminal_seq"], seq + replay.len() as u64);
                assert_eq!(data["event"], "output");
                assert!(data.get("part").is_none() && data.get("parts").is_none());
                assert!(data.to_string().len() <= MAX_DATA);
                replay.extend(STANDARD.decode(data["data"].as_str().unwrap()).unwrap());
            }
            assert_eq!(replay, bytes);
        }
    }
}

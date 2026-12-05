//! The one link between Misty and its `misty-agents` worker: numbered channels over the worker's
//! stdin and stdout, each a byte stream of its own in both directions. Misty opens a channel for
//! each model it loads, for hearing and for each page or document it reads, and the worker serves
//! each on a thread of its own. A channel lasts while both ends hold it: dropping one end closes it
//! for the other, and the worker ending closes every channel.
//!
//! A frame is the channel's number (u32), its kind (u8) and its payload's length (u32), all
//! little-endian, then the payload.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub const MOST_FRAME_BYTES: usize = 1 << 20;

const OPEN: u8 = 1;
const DATA: u8 = 2;
const FINISH: u8 = 3;
const CLOSE: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Models,
    Hearing,
    ReadPage,
    ReadDocument,
    DocumentText,
    Command,
}

impl Service {
    fn code(self) -> u8 {
        match self {
            Self::Models => 1,
            Self::Hearing => 2,
            Self::ReadPage => 3,
            Self::ReadDocument => 4,
            Self::DocumentText => 5,
            Self::Command => 6,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            1 => Self::Models,
            2 => Self::Hearing,
            3 => Self::ReadPage,
            4 => Self::ReadDocument,
            5 => Self::DocumentText,
            6 => Self::Command,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Interactive,
    Normal,
    Background,
}

impl Priority {
    fn code(self) -> u8 {
        match self {
            Self::Interactive => 1,
            Self::Normal => 2,
            Self::Background => 3,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Interactive,
            2 => Self::Normal,
            _ => Self::Background,
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn write_frame(output: &mut dyn Write, id: u32, kind: u8, payload: &[u8]) -> io::Result<()> {
    let mut frame = Vec::with_capacity(9 + payload.len());
    frame.extend_from_slice(&id.to_le_bytes());
    frame.push(kind);
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(payload);
    output.write_all(&frame)?;
    output.flush()
}

fn read_frame(input: &mut dyn Read) -> io::Result<Option<(u32, u8, Vec<u8>)>> {
    let mut head = [0u8; 9];
    match input.read_exact(&mut head) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let id = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let kind = head[4];
    let length = u32::from_le_bytes([head[5], head[6], head[7], head[8]]) as usize;
    if length > MOST_FRAME_BYTES {
        return Err(io::Error::other("a frame over the link's limit"));
    }
    let mut payload = vec![0u8; length];
    input.read_exact(&mut payload)?;
    Ok(Some((id, kind, payload)))
}

type Incoming = Sender<Option<Vec<u8>>>;

struct Shared {
    output: Mutex<Box<dyn Write + Send>>,
    routes: Mutex<HashMap<u32, Incoming>>,
    alive: AtomicBool,
}

impl Shared {
    fn send(&self, id: u32, kind: u8, payload: &[u8]) -> io::Result<()> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the worker stopped",
            ));
        }
        let mut output = lock(&self.output);
        let pieces: Vec<&[u8]> = if payload.is_empty() {
            vec![payload]
        } else {
            payload.chunks(MOST_FRAME_BYTES).collect()
        };
        for piece in pieces {
            if let Err(error) = write_frame(&mut **output, id, kind, piece) {
                drop(output);
                self.stop();
                return Err(error);
            }
        }
        Ok(())
    }

    fn deliver(&self, id: u32, kind: u8, payload: Vec<u8>) -> Option<u8> {
        match kind {
            DATA => {
                if let Some(route) = lock(&self.routes).get(&id) {
                    let _ = route.send(Some(payload));
                }
                None
            }
            FINISH => {
                if let Some(route) = lock(&self.routes).get(&id) {
                    let _ = route.send(None);
                }
                None
            }
            CLOSE => {
                if let Some(route) = lock(&self.routes).remove(&id) {
                    let _ = route.send(None);
                }
                None
            }
            other => Some(other),
        }
    }

    fn stop(&self) {
        self.alive.store(false, Ordering::SeqCst);
        for (_, route) in lock(&self.routes).drain() {
            let _ = route.send(None);
        }
    }
}

struct End {
    shared: Arc<Shared>,
    id: u32,
}

impl Drop for End {
    fn drop(&mut self) {
        lock(&self.shared.routes).remove(&self.id);
        let _ = self.shared.send(self.id, CLOSE, &[]);
    }
}
pub struct ChannelReader {
    end: Arc<End>,
    incoming: Receiver<Option<Vec<u8>>>,
    buffer: Vec<u8>,
    at: usize,
    ended: bool,
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.at >= self.buffer.len() {
            if self.ended {
                return Ok(0);
            }
            match self.incoming.recv() {
                Ok(Some(bytes)) => {
                    self.buffer = bytes;
                    self.at = 0;
                }
                Ok(None) | Err(_) => {
                    self.ended = true;
                    return Ok(0);
                }
            }
        }
        let count = out.len().min(self.buffer.len() - self.at);
        out[..count].copy_from_slice(&self.buffer[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}

impl ChannelReader {
    pub fn channel(&self) -> u32 {
        self.end.id
    }
}
pub struct ChannelWriter {
    end: Arc<End>,
}

impl Write for ChannelWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.end.shared.send(self.end.id, DATA, bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl ChannelWriter {
    pub fn finish(&mut self) -> io::Result<()> {
        self.end.shared.send(self.end.id, FINISH, &[])
    }
}

fn channel_on(shared: &Arc<Shared>, id: u32) -> (ChannelReader, ChannelWriter) {
    let (sender, receiver) = channel();
    lock(&shared.routes).insert(id, sender);
    let end = Arc::new(End {
        shared: shared.clone(),
        id,
    });
    (
        ChannelReader {
            end: end.clone(),
            incoming: receiver,
            buffer: Vec::new(),
            at: 0,
            ended: false,
        },
        ChannelWriter { end },
    )
}
pub struct Link {
    shared: Arc<Shared>,
    next: AtomicU32,
}

impl Link {
    pub fn new(
        input: impl Write + Send + 'static,
        output: impl Read + Send + 'static,
        ended: impl FnOnce() + Send + 'static,
    ) -> io::Result<Arc<Self>> {
        let shared = Arc::new(Shared {
            output: Mutex::new(Box::new(input)),
            routes: Mutex::default(),
            alive: AtomicBool::new(true),
        });
        let reading = shared.clone();
        let mut output = io::BufReader::new(output);
        std::thread::Builder::new()
            .name("misty-agents link".into())
            .spawn(move || {
                while let Ok(Some((id, kind, payload))) = read_frame(&mut output) {
                    reading.deliver(id, kind, payload);
                }
                reading.stop();
                ended();
            })?;
        Ok(Arc::new(Self {
            shared,
            next: AtomicU32::new(1),
        }))
    }

    pub fn alive(&self) -> bool {
        self.shared.alive.load(Ordering::SeqCst)
    }
    pub fn stop(&self) {
        self.shared.stop();
    }

    pub fn open(
        &self,
        service: Service,
        priority: Priority,
    ) -> io::Result<(ChannelReader, ChannelWriter)> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let ends = channel_on(&self.shared, id);
        self.shared
            .send(id, OPEN, &[service.code(), priority.code()])?;
        Ok(ends)
    }
}
pub fn serve(
    input: impl Read,
    output: impl Write + Send + 'static,
    handle: impl Fn(Service, Priority, ChannelReader, ChannelWriter) + Send + Sync + 'static,
) {
    let shared = Arc::new(Shared {
        output: Mutex::new(Box::new(output)),
        routes: Mutex::default(),
        alive: AtomicBool::new(true),
    });
    let handle = Arc::new(handle);
    let mut input = io::BufReader::new(input);
    while let Ok(Some((id, kind, payload))) = read_frame(&mut input) {
        if kind != OPEN {
            shared.deliver(id, kind, payload);
            continue;
        }
        let (Some(&service), Some(&priority)) = (payload.first(), payload.get(1)) else {
            continue;
        };
        let Some(service) = Service::from_code(service) else {
            let _ = shared.send(id, CLOSE, &[]);
            continue;
        };
        let (reader, writer) = channel_on(&shared, id);
        let handle = handle.clone();
        let priority = Priority::from_code(priority);
        let _ = std::thread::Builder::new()
            .name(format!("channel {id}"))
            .spawn(move || handle(service, priority, reader, writer));
    }
    shared.stop();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixStream;

    fn pair() -> (UnixStream, UnixStream) {
        UnixStream::pair().unwrap()
    }

    #[test]
    fn channels_carry_bytes_both_ways_and_end_on_finish() {
        let (to_worker_misty, to_worker_worker) = pair();
        let (from_worker_worker, from_worker_misty) = pair();
        std::thread::spawn(move || {
            serve(
                to_worker_worker,
                from_worker_worker,
                |service, _, mut reader, mut writer| {
                    let mut asked = Vec::new();
                    reader.read_to_end(&mut asked).unwrap();
                    let answer = format!("{service:?}:{}", String::from_utf8(asked).unwrap());
                    writer.write_all(answer.as_bytes()).unwrap();
                    writer.finish().unwrap();
                },
            );
        });
        let link = Link::new(to_worker_misty, from_worker_misty, || {}).unwrap();
        let mut ends = Vec::new();
        for word in ["one", "two"] {
            let (reader, mut writer) = link.open(Service::ReadPage, Priority::Background).unwrap();
            writer.write_all(word.as_bytes()).unwrap();
            writer.finish().unwrap();
            ends.push((reader, writer));
        }
        let answers: Vec<String> = ends
            .into_iter()
            .map(|(reader, _writer)| {
                let mut line = String::new();
                BufReader::new(reader).read_line(&mut line).unwrap();
                line
            })
            .collect();
        assert_eq!(answers, ["ReadPage:one", "ReadPage:two"]);
    }

    #[test]
    fn a_stopped_worker_ends_every_channel() {
        let (to_worker_misty, _to_worker_worker) = pair();
        let (from_worker_worker, from_worker_misty) = pair();
        let link = Link::new(to_worker_misty, from_worker_misty, || {}).unwrap();
        let (mut reader, _writer) = link.open(Service::Models, Priority::Interactive).unwrap();
        drop(from_worker_worker);
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty());
        assert!(!link.alive());
    }
}

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{BufReader, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::protocol::{self, bytes_to_samples, samples_to_bytes, Answer, Call, Message, Request};
use crate::{reason, HearingEvent, HearingSpec, Phrase, VadSpec, SAMPLE_RATE};

use agents_link::{ChannelReader, ChannelWriter, Priority};

pub type Connect = fn(Priority) -> Result<(ChannelReader, ChannelWriter), String>;

const REPLAY_SECONDS: usize = 10;

type Reply = (Result<Answer, String>, Vec<u8>);
type Notify = Arc<dyn Fn(HearingEvent) + Send + Sync>;

static CONNECT: OnceLock<Connect> = OnceLock::new();
static CURRENT: Mutex<Option<Arc<Connection>>> = Mutex::new(None);
static CALLS: AtomicU64 = AtomicU64::new(1);

pub fn use_worker(connect: Connect) {
    let _ = CONNECT.set(connect);
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Route {
    notify: Notify,
    closing: bool,
}

struct Connection {
    input: Mutex<ChannelWriter>,
    waiting: Mutex<HashMap<u64, Sender<Reply>>>,
    routes: Mutex<HashMap<u64, Route>>,
    alive: AtomicBool,
}

impl Connection {
    fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    fn write(&self, id: u64, request: Request, payload: &[u8]) -> Result<(), String> {
        let frame =
            protocol::encode(&Call { id, request }, payload).map_err(|_| reason("failed"))?;
        let mut input = lock(&self.input);
        let written = input.write_all(&frame).and_then(|_| input.flush());
        drop(input);
        if written.is_err() {
            self.fail();
            return Err(reason("failed"));
        }
        Ok(())
    }

    fn call(&self, request: Request, payload: &[u8]) -> Result<(Answer, Vec<u8>), String> {
        let id = CALLS.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = channel();
        {
            let mut waiting = lock(&self.waiting);
            if !self.alive() {
                return Err(reason("failed"));
            }
            waiting.insert(id, sender);
        }
        if let Err(error) = self.write(id, request, payload) {
            lock(&self.waiting).remove(&id);
            return Err(error);
        }
        match receiver.recv() {
            Ok((Ok(answer), bytes)) => Ok((answer, bytes)),
            Ok((Err(error), _)) => Err(error),
            Err(_) => Err(reason("failed")),
        }
    }

    fn send(&self, request: Request) {
        if self.alive() {
            let _ = self.write(CALLS.fetch_add(1, Ordering::SeqCst), request, &[]);
        }
    }

    fn follow(&self, hearing: u64, notify: Notify) {
        lock(&self.routes).insert(
            hearing,
            Route {
                notify,
                closing: false,
            },
        );
    }

    fn closing(&self, hearing: u64) {
        if let Some(route) = lock(&self.routes).get_mut(&hearing) {
            route.closing = true;
        }
    }

    fn route(&self, hearing: u64, event: HearingEvent) {
        let notify = {
            let mut routes = lock(&self.routes);
            let notify = routes.get(&hearing).map(|route| route.notify.clone());
            if event == HearingEvent::Closed {
                routes.remove(&hearing);
            }
            notify
        };
        if let Some(notify) = notify {
            notify(event);
        }
    }

    fn fail(&self) {
        let waiting = {
            let mut waiting = lock(&self.waiting);
            self.alive.store(false, Ordering::SeqCst);
            std::mem::take(&mut *waiting)
        };
        drop(waiting);
        let closing: Vec<Notify> = lock(&self.routes)
            .drain()
            .filter(|(_, route)| route.closing)
            .map(|(_, route)| route.notify)
            .collect();
        for notify in closing {
            notify(HearingEvent::Closed);
        }
    }

    fn read(&self, output: ChannelReader) {
        let mut output = BufReader::new(output);
        while let Ok(Some((message, payload))) = protocol::read_frame::<Message>(&mut output) {
            match message {
                Message::Reply { id, answer } => {
                    if let Some(waiting) = lock(&self.waiting).remove(&id) {
                        let _ = waiting.send((answer, payload));
                    }
                }
                Message::Event { hearing, event } => self.route(hearing, event),
            }
        }
        self.fail();
    }
}

fn connection() -> Result<Arc<Connection>, String> {
    let mut current = lock(&CURRENT);
    if let Some(open) = current.as_ref().filter(|open| open.alive()) {
        return Ok(open.clone());
    }
    let connect = CONNECT.get().ok_or_else(|| reason("failed"))?;
    let (output, input) = connect(Priority::Interactive)?;
    let opened = Arc::new(Connection {
        input: Mutex::new(input),
        waiting: Mutex::default(),
        routes: Mutex::default(),
        alive: AtomicBool::new(true),
    });
    let reader = opened.clone();
    std::thread::Builder::new()
        .name("hearing".into())
        .spawn(move || reader.read(output))
        .map_err(|_| reason("failed"))?;
    *current = Some(opened.clone());
    Ok(opened)
}

struct Held {
    slot: Mutex<Option<(Arc<Connection>, u64)>>,
}

impl Held {
    fn new() -> Self {
        Self {
            slot: Mutex::new(None),
        }
    }

    fn get(&self, open: impl FnOnce() -> Request) -> Result<(Arc<Connection>, u64), String> {
        let mut slot = lock(&self.slot);
        if let Some((connection, handle)) = slot.as_ref().filter(|(open, _)| open.alive()) {
            return Ok((connection.clone(), *handle));
        }
        let connection = connection()?;
        let Answer::Opened { handle } = connection.call(open(), &[])?.0 else {
            return Err(reason("failed"));
        };
        *slot = Some((connection.clone(), handle));
        Ok((connection, handle))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some((connection, handle)) = lock(&self.slot).take() {
            connection.send(Request::Forget { handle });
        }
    }
}

pub struct Recognizer {
    spec: HearingSpec,
    language: Option<String>,
    held: Held,
}

impl Recognizer {
    pub fn open(spec: &HearingSpec, language: Option<&str>) -> Result<Self, String> {
        let recognizer = Self {
            spec: spec.clone(),
            language: language.map(str::to_string),
            held: Held::new(),
        };
        recognizer.handle()?;
        Ok(recognizer)
    }

    fn handle(&self) -> Result<(Arc<Connection>, u64), String> {
        self.held.get(|| Request::OpenRecognizer {
            spec: self.spec.clone(),
            language: self.language.clone(),
        })
    }

    pub fn recognize(&self, samples: &[f32], offset: f64) -> Phrase {
        let heard = self.handle().and_then(|(connection, recognizer)| {
            connection.call(
                Request::Recognize { recognizer, offset },
                &samples_to_bytes(samples),
            )
        });
        match heard {
            Ok((Answer::Phrase { phrase }, _)) => phrase,
            _ => Phrase {
                start: offset,
                end: offset + samples.len() as f64 / SAMPLE_RATE as f64,
                ..Phrase::default()
            },
        }
    }
}

fn phrases(answer: (Answer, Vec<u8>)) -> Result<Vec<crate::Phrase>, String> {
    match answer.0 {
        Answer::Phrases { phrases } => Ok(phrases),
        _ => Err(reason("failed")),
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "the caller checks the recording against what's granted before handing its path here"
)]
fn recording(path: &Path) -> Result<(Vec<u8>, Option<String>), String> {
    let size = std::fs::metadata(path).map_err(|_| reason("file"))?.len();
    if size == 0 || size > protocol::MOST_FRAME_BYTES as u64 {
        return Err(reason("file"));
    }
    let bytes = std::fs::read(path).map_err(|_| reason("file"))?;
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    Ok((bytes, extension))
}

pub fn recognize_file(
    recognizer: &Recognizer,
    vad: &VadSpec,
    path: &Path,
) -> Result<Vec<Phrase>, String> {
    let (bytes, extension) = recording(path)?;
    let (connection, handle) = recognizer.handle()?;
    phrases(connection.call(
        Request::RecognizeFile {
            recognizer: handle,
            vad: vad.clone(),
            extension,
        },
        &bytes,
    )?)
}

pub fn recognize_samples(
    recognizer: &Recognizer,
    vad: &VadSpec,
    samples: &[f32],
) -> Result<Vec<Phrase>, String> {
    let (connection, handle) = recognizer.handle()?;
    phrases(connection.call(
        Request::RecognizeSamples {
            recognizer: handle,
            vad: vad.clone(),
        },
        &samples_to_bytes(samples),
    )?)
}

pub fn decode_file(path: &Path) -> Result<Vec<f32>, String> {
    let (recording, extension) = recording(path)?;
    let (answer, bytes) = connection()?.call(Request::DecodeFile { extension }, &recording)?;
    match answer {
        Answer::Samples => Ok(bytes_to_samples(&bytes)),
        _ => Err(reason("file")),
    }
}

pub fn resample(samples: &[f32], rate: i32) -> Vec<f32> {
    if rate == SAMPLE_RATE || samples.is_empty() {
        return samples.to_vec();
    }
    let resampled = connection().and_then(|connection| {
        connection.call(Request::Resample { rate }, &samples_to_bytes(samples))
    });
    match resampled {
        Ok((Answer::Samples, bytes)) => bytes_to_samples(&bytes),
        _ => samples.to_vec(),
    }
}

pub struct Hearing {
    recognizer: Arc<Recognizer>,
    vad: VadSpec,
    notify: Notify,
    slot: Mutex<Option<(Arc<Connection>, u64)>>,
    inputs: Mutex<BTreeSet<String>>,
    recent: Mutex<HashMap<String, VecDeque<f32>>>,
    opened_once: AtomicBool,
    closed: AtomicBool,
}

impl Hearing {
    pub fn open(
        recognizer: Arc<Recognizer>,
        vad: VadSpec,
        notify: impl Fn(HearingEvent) + Send + Sync + 'static,
    ) -> Self {
        Self {
            recognizer,
            vad,
            notify: Arc::new(notify),
            slot: Mutex::new(None),
            inputs: Mutex::default(),
            recent: Mutex::default(),
            opened_once: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        }
    }

    fn held(&self) -> Result<(Arc<Connection>, u64, bool), String> {
        let mut slot = lock(&self.slot);
        if let Some((connection, hearing)) = slot.as_ref().filter(|(open, _)| open.alive()) {
            return Ok((connection.clone(), *hearing, false));
        }
        let (connection, recognizer) = self.recognizer.handle()?;
        let Answer::Opened { handle } = connection
            .call(
                Request::OpenHearing {
                    recognizer,
                    vad: self.vad.clone(),
                },
                &[],
            )?
            .0
        else {
            return Err(reason("failed"));
        };
        connection.follow(handle, self.notify.clone());
        *slot = Some((connection.clone(), handle));
        let reopened = self.opened_once.swap(true, Ordering::SeqCst);
        Ok((connection, handle, reopened))
    }

    fn remember(&self, input: &str, samples: &[f32]) {
        let most = REPLAY_SECONDS * SAMPLE_RATE as usize;
        let mut recent = lock(&self.recent);
        let kept = recent.entry(input.to_string()).or_default();
        kept.extend(samples.iter().copied());
        let extra = kept.len().saturating_sub(most);
        kept.drain(..extra);
    }

    fn replay(&self, connection: &Connection, hearing: u64) -> Result<(), String> {
        let recent: Vec<(String, Vec<f32>)> = lock(&self.recent)
            .iter()
            .map(|(input, samples)| (input.clone(), samples.iter().copied().collect()))
            .collect();
        for (input, samples) in recent {
            connection.call(
                Request::Push { hearing, input },
                &samples_to_bytes(&samples),
            )?;
        }
        Ok(())
    }

    fn send(&self, input: &str, samples: &[f32]) -> Result<(), String> {
        let (connection, hearing, reopened) = self.held()?;
        if reopened {
            return self.replay(&connection, hearing);
        }
        connection
            .call(
                Request::Push {
                    hearing,
                    input: input.to_string(),
                },
                &samples_to_bytes(samples),
            )
            .map(drop)
    }

    fn open_now(&self) -> Option<(Arc<Connection>, u64)> {
        lock(&self.slot)
            .as_ref()
            .filter(|(open, _)| open.alive())
            .cloned()
    }

    pub fn push(&self, input: &str, samples: &[f32]) -> Result<(), String> {
        if self.closed.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.remember(input, samples);
        if self.send(input, samples).is_err() {
            self.send(input, samples)?;
        }
        lock(&self.inputs).insert(input.to_string());
        Ok(())
    }

    pub fn flush(&self, input: &str) {
        if let Some((connection, hearing)) = self.open_now() {
            let input = input.to_string();
            let _ = connection.call(Request::Flush { hearing, input }, &[]);
        }
    }

    pub fn reset(&self, input: &str) {
        lock(&self.recent).remove(input);
        if let Some((connection, hearing)) = self.open_now() {
            let input = input.to_string();
            let _ = connection.call(Request::Reset { hearing, input }, &[]);
        }
    }

    pub fn remove(&self, input: &str) {
        lock(&self.inputs).remove(input);
        lock(&self.recent).remove(input);
        if let Some((connection, hearing)) = self.open_now() {
            let input = input.to_string();
            let _ = connection.call(Request::Remove { hearing, input }, &[]);
        }
    }

    pub fn inputs(&self) -> Vec<String> {
        lock(&self.inputs).iter().cloned().collect()
    }

    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        lock(&self.inputs).clear();
        lock(&self.recent).clear();
        let open = lock(&self.slot).take().filter(|(open, _)| open.alive());
        match open {
            Some((connection, hearing)) => {
                connection.closing(hearing);
                let _ = connection.call(Request::CloseHearing { hearing }, &[]);
            }
            None => (self.notify)(HearingEvent::Closed),
        }
    }
}

impl Drop for Hearing {
    fn drop(&mut self) {
        self.close();
    }
}

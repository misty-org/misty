//! The app's side of the models: each model Misty loads is a channel of its own to the
//! `misty-agents` worker, which opens the model on the first request and unloads it when the channel
//! closes. At most `MOST_LOADED` models other than the voice stay loaded: opening another closes
//! the one used least lately, which opens again on its next call. A picture is read here and sent
//! in the request, since the worker reads nothing outside Misty's models folder. If the worker
//! stops, the next call opens the model again.

use std::collections::BTreeMap;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use agents_link::{ChannelReader, ChannelWriter, Priority};

use crate::protocol::{self, bytes_to_floats, bytes_to_vectors, Answer, Reply, Request};
use crate::{reason, Recipe};

pub type Connect = fn(Priority) -> Result<(ChannelReader, ChannelWriter), String>;

static CONNECT: OnceLock<Connect> = OnceLock::new();

const MOST_LOADED: usize = 3;

static LOADED: Mutex<Vec<Weak<Slot>>> = Mutex::new(Vec::new());
static CLOCK: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct Slot {
    running: Mutex<Option<Running>>,
    used: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn make_room(opening: &Arc<Slot>) {
    let mut loaded = lock(&LOADED);
    loaded.retain(|slot| slot.strong_count() > 0);
    if !loaded
        .iter()
        .any(|slot| std::ptr::eq(slot.as_ptr(), Arc::as_ptr(opening)))
    {
        loaded.push(Arc::downgrade(opening));
    }
    let mut open: Vec<(u64, Arc<Slot>)> = loaded
        .iter()
        .filter_map(Weak::upgrade)
        .filter(|slot| !Arc::ptr_eq(slot, opening))
        .filter_map(|slot| {
            let held = slot.running.try_lock().ok()?.is_some();
            held.then(|| (slot.used.load(Ordering::SeqCst), slot.clone()))
        })
        .collect();
    drop(loaded);
    open.sort_by_key(|(used, _)| *used);
    let over = (open.len() + 1).saturating_sub(MOST_LOADED);
    for (_, slot) in open.into_iter().take(over) {
        if let Ok(mut running) = slot.running.try_lock() {
            *running = None;
        }
    }
}

pub fn use_worker(connect: Connect) {
    let _ = CONNECT.set(connect);
}

#[allow(
    clippy::disallowed_methods,
    reason = "the model's folder is Misty's own download, and the sandbox needs its real path"
)]
fn real_folder(dir: &Path) -> Result<PathBuf, String> {
    let real = std::fs::canonicalize(dir).map_err(|_| reason("model"))?;
    std::fs::metadata(&real)
        .ok()
        .filter(|metadata| metadata.is_dir())
        .map(|_| real)
        .ok_or_else(|| reason("model"))
}

#[allow(
    clippy::disallowed_methods,
    reason = "the caller checks the picture against what's granted before handing its path here"
)]
fn read_picture(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|_| reason("picture"))?;
    if bytes.is_empty() || bytes.len() > protocol::MOST_FRAME_BYTES {
        return Err(reason("picture"));
    }
    Ok(bytes)
}

type Answered = (Result<Answer, String>, Vec<u8>);

struct Running {
    input: ChannelWriter,
    output: BufReader<ChannelReader>,
}

impl Running {
    fn connect(priority: Priority) -> Result<Self, String> {
        let connect = CONNECT.get().ok_or_else(|| reason("missing"))?;
        let (output, input) = connect(priority)?;
        Ok(Self {
            input,
            output: BufReader::new(output),
        })
    }

    fn call(&mut self, request: &Request, payload: &[u8]) -> Option<Answered> {
        let frame = protocol::encode(request, payload).ok()?;
        self.input.write_all(&frame).ok()?;
        self.input.flush().ok()?;
        let (reply, bytes) = protocol::read_frame::<Reply>(&mut self.output).ok()??;
        Some((reply.answer, bytes))
    }
}

pub struct ModelsClient {
    dir: PathBuf,
    recipe: Recipe,
    files: BTreeMap<String, String>,
    slot: Arc<Slot>,
}

impl ModelsClient {
    pub fn start(
        dir: &Path,
        recipe: &Recipe,
        files: &BTreeMap<String, String>,
    ) -> Result<Self, String> {
        if let Some(problem) = recipe.problem() {
            return Err(reason(problem));
        }
        let client = Self {
            dir: real_folder(dir)?,
            recipe: recipe.clone(),
            files: files.clone(),
            slot: Arc::default(),
        };
        let mut running = lock(&client.slot.running);
        client.ready(&mut running)?;
        drop(running);
        Ok(client)
    }

    fn open(&self) -> Result<Running, String> {
        let priority = if self.speech() {
            Priority::Interactive
        } else {
            Priority::Background
        };
        let mut running = Running::connect(priority)?;
        let open = Request::Open {
            recipe: self.recipe.clone(),
            dir: self.dir.clone(),
            files: self.files.clone(),
        };
        match running.call(&open, &[]) {
            Some((Ok(Answer::Opened), _)) => Ok(running),
            Some((Err(error), _)) => Err(error),
            _ => Err(reason("model")),
        }
    }

    fn speech(&self) -> bool {
        self.recipe.speech.is_some()
    }

    fn ready<'a>(&self, running: &'a mut Option<Running>) -> Result<&'a mut Running, String> {
        self.slot
            .used
            .store(CLOCK.fetch_add(1, Ordering::SeqCst), Ordering::SeqCst);
        if running.is_none() {
            if !self.speech() {
                make_room(&self.slot);
            }
            *running = Some(self.open()?);
        }
        running.as_mut().ok_or_else(|| reason("failed"))
    }

    fn call(&mut self, request: Request, payload: &[u8]) -> Result<(Answer, Vec<u8>), String> {
        let mut held = lock(&self.slot.running);
        let answered = self.ready(&mut held)?.call(&request, payload);
        match answered {
            Some((Ok(answer), bytes)) => Ok((answer, bytes)),
            Some((Err(error), _)) => Err(error),
            None => {
                *held = None;
                Err(reason("failed"))
            }
        }
    }

    pub fn embed_text(&mut self, texts: &[String], query: bool) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let request = Request::EmbedText {
            texts: texts.to_vec(),
            query,
        };
        match self.call(request, &[])? {
            (Answer::Vectors { count, width }, bytes) if count == texts.len() => {
                bytes_to_vectors(&bytes, count, width).ok_or_else(|| reason("failed"))
            }
            _ => Err(reason("failed")),
        }
    }

    pub fn embed_picture(&mut self, path: &Path) -> Result<Vec<f32>, String> {
        let picture = read_picture(path)?;
        match self.call(Request::EmbedPicture, &picture)? {
            (Answer::Vector { width }, bytes) if bytes.len() == width * 4 => {
                Ok(bytes_to_floats(&bytes))
            }
            _ => Err(reason("failed")),
        }
    }

    pub fn label(
        &mut self,
        path: &Path,
        labels: &[String],
        top: usize,
    ) -> Result<Vec<(String, f32)>, String> {
        if labels.is_empty() || top == 0 {
            return Ok(Vec::new());
        }
        let picture = read_picture(path)?;
        let request = Request::Label {
            labels: labels.to_vec(),
            top,
        };
        match self.call(request, &picture)? {
            (Answer::Labels { labels }, _) => Ok(labels),
            _ => Err(reason("failed")),
        }
    }

    pub fn speak(
        &mut self,
        text: &str,
        voice: &str,
        language: Option<&str>,
        speed: f32,
    ) -> Result<(Vec<f32>, u32), String> {
        let request = Request::Speak {
            text: text.to_string(),
            voice: voice.to_string(),
            language: language.map(str::to_string),
            speed,
        };
        match self.call(request, &[])? {
            (Answer::Speech { rate }, bytes) if bytes.len() % 4 == 0 => {
                Ok((bytes_to_floats(&bytes), rate))
            }
            _ => Err(reason("failed")),
        }
    }

    pub fn caption(&mut self, path: &Path) -> Result<String, String> {
        let picture = read_picture(path)?;
        match self.call(Request::Caption, &picture)? {
            (Answer::Caption { text }, _) => Ok(text),
            _ => Err(reason("failed")),
        }
    }
}

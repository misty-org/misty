//! Search by meaning, from this crate's side: the content job hands each text it reads and each
//! picture in a place marked for content to the app's embedder (`set_embedder`), which runs the
//! person's text and picture models from Misty's registry and keeps the vectors. This crate runs no
//! model; it only says what to read (`set_reading`) and reads everything again when the models in
//! use change (`read_again`).
use std::sync::{
    atomic::{AtomicBool, Ordering},
    OnceLock,
};

use crate::{SourceId, Sources};

pub const MOST_PICTURE: u64 = 64 * 1024 * 1024;

pub enum Read<'a> {
    Text(&'a str),
    Picture(&'a [u8]),
}

pub struct Found<'a> {
    pub source: &'a SourceId,
    pub path: &'a str,
    pub name: &'a str,
    pub content_id: Option<&'a str>,
    pub read: Read<'a>,
}

type Embedder = dyn Fn(Found) + Send + Sync;

static EMBEDDER: OnceLock<Box<Embedder>> = OnceLock::new();
static TEXT: AtomicBool = AtomicBool::new(false);
static PICTURES: AtomicBool = AtomicBool::new(false);

pub fn set_embedder(embed: impl Fn(Found) + Send + Sync + 'static) {
    let _ = EMBEDDER.set(Box::new(embed));
}

pub fn set_reading(text: bool, pictures: bool) {
    TEXT.store(text, Ordering::SeqCst);
    PICTURES.store(pictures, Ordering::SeqCst);
}

pub fn wants_text() -> bool {
    TEXT.load(Ordering::SeqCst) && EMBEDDER.get().is_some()
}

pub fn wants_pictures() -> bool {
    PICTURES.load(Ordering::SeqCst) && EMBEDDER.get().is_some()
}

pub(crate) fn hand(found: Found) {
    if let Some(embed) = EMBEDDER.get() {
        embed(found);
    }
}

pub fn read_again() {
    let Ok(sources) = Sources::get() else {
        return;
    };
    let Ok(all) = sources.list() else {
        return;
    };
    for source in all.into_iter().filter(|source| source.contents) {
        if let Ok(store) = sources.store(&source.id) {
            let _ = store.forget_text();
        }
        if let Ok(jobs) = crate::index::queue() {
            let _ = jobs.dispatch(crate::index::ContentJob {
                source: source.id.0.clone(),
                name: source.name.clone(),
            });
        }
    }
}

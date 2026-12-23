// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Sources: every place Files reaches. A source is an origin (a folder or a whole drive on this
//! computer, a network share, a cloud store, a server), how its contents arrive (a walk and a
//! watcher, or a listing) and a store on this computer that remembers what it held. The store keeps
//! two kinds of rows apart: what the origin reported, rebuilt by the next scan, and what people
//! added (tags), which no scan touches. A source whose origin stops answering stays searchable from
//! its store, marked degraded or lost rather than emptied. Nothing here is ever synced.
pub mod bytes;
pub mod cloud;
pub mod content_id;
pub mod content_index;
pub mod copies;
mod drives;
pub mod index;
pub mod media;
pub mod model;
pub mod registry;
pub mod sftp;
pub mod store;
pub mod sums;
pub mod sync;
pub mod text;
pub mod volumes;
pub mod watch;
pub mod web;
mod webdav;

pub use model::{Availability, Origin, Source, SourceId, SourceKind};
pub use registry::Sources;

#[derive(Debug, Clone, thiserror::Error)]
pub enum SourceError {
    #[error("That source isn't there any more.")]
    NotFound,
    #[error("It isn't there any more.")]
    Missing,
    #[error("Something named {0} is already there.")]
    Taken(String),
    #[error("It changed since it was read, so it was left alone. Look at it again first.")]
    Changed,
    /// The place didn't answer. The text says what was tried.
    #[error("{0}")]
    Offline(String),
    #[error("The storage refused: check the account's access.")]
    Refused,
    #[error("The sign-in for this place ended. Sign in to it again in Settings.")]
    SignedOut,
    #[error("The storage is full.")]
    Full,
    #[error("{0}")]
    Io(String),
    #[error("Misty couldn't read its list of places: {0}")]
    Store(String),
    #[error("The content index couldn't be used: {0}")]
    Index(String),
    #[error("{0}")]
    Cloud(String),
    #[error("{0}")]
    Invalid(String),
    #[error("Two items there are named {0}. Rename one in Google Drive first.")]
    SharedName(String),
}

impl SourceError {
    pub fn offline(&self) -> bool {
        matches!(self, Self::Offline(_))
    }

    pub fn missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    /// Whether the whole place can't go on, so asking it about the next item is no use.
    pub fn stops_all(&self) -> bool {
        matches!(self, Self::Offline(_) | Self::SignedOut | Self::Full)
    }
}

impl From<rusqlite::Error> for SourceError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(error.to_string())
    }
}

impl From<std::io::Error> for SourceError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::NotFound => Self::Missing,
            _ => Self::Io(error.to_string()),
        }
    }
}

pub type SourceResult<T> = Result<T, SourceError>;

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn millis(time: Option<std::time::SystemTime>) -> i64 {
    time.and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

pub fn register_jobs(kinds: &mut jobs::Kinds) {
    kinds
        .add::<index::IndexJob>()
        .add::<index::ContentJob>()
        .add::<cloud::ListJob>()
        .add::<sync::SyncJob>();
}

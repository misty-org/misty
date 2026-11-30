// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Sources: every place Files reaches, after Spacedrive's model. A source is an origin (a folder or
//! a whole drive on this computer, a network share, a cloud store, a folder on one of the person's
//! other computers), how its contents arrive (a walk and a watcher, a listing, a peer's index) and
//! a store on this computer that remembers what it held. The store keeps two kinds of rows apart:
//! what the origin reported, rebuilt by the next scan, and what people added (notes), which no scan
//! touches. A source whose origin stops answering stays searchable from its store, marked degraded
//! or lost rather than emptied. Everything lives under `<shared>/sources/`, never synced.
pub mod bytes;
pub mod cloud;
pub mod content_id;
pub mod content_index;
pub mod copies;
pub mod index;
pub mod meaning;
pub mod media;
pub mod model;
pub mod peer;
pub mod registry;
pub mod sftp;
pub mod store;
pub mod sync;
pub mod text;
pub mod volumes;
pub mod watch;

pub use model::{Availability, Origin, Source, SourceId, SourceKind};
pub use registry::Sources;

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("That source isn't there any more.")]
    NotFound,
    #[error("{0}")]
    Io(String),
    #[error("Misty couldn't read its list of places: {0}")]
    Store(String),
    #[error("The content index couldn't be used: {0}")]
    Index(String),
    #[error("{0}")]
    Cloud(String),
    #[error("{0}")]
    Peer(String),
    #[error("{0}")]
    Invalid(String),
}

impl From<rusqlite::Error> for SourceError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(error.to_string())
    }
}

impl From<std::io::Error> for SourceError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

pub type SourceResult<T> = Result<T, SourceError>;

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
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

//! What every way to reach a place answers with, whether it is a folder here, a cloud store, a share or
//! a server. Paths are relative to the place's top with `/` between names.
use std::{future::Future, pin::Pin};

use serde::{Deserialize, Serialize};

use crate::sources::SourceResult;

pub type Boxed<'a, T> = Pin<Box<dyn Future<Output = SourceResult<T>> + Send + 'a>>;

pub const READ_MOST: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    pub path: String,
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub modified: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    /// Shown by the storage, with no bytes to copy, such as a Google Doc.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub online_only: bool,
}

impl Stat {
    /// Whether two looks at one item saw the same version of it.
    pub fn same_version(&self, other: &Self) -> bool {
        match (&self.etag, &other.etag) {
            (Some(one), Some(two)) => one.trim_matches('"') == two.trim_matches('"'),
            (None, None) => self.size == other.size && self.modified == other.modified,
            // One look was a listing, which may say its times more exactly than the other.
            _ => self.size == other.size && self.modified / 1000 == other.modified / 1000,
        }
    }
}

pub trait ByteProvider: Send + Sync {
    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat>;
    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>>;
    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>>;
    fn remote(&self) -> bool {
        true
    }
}

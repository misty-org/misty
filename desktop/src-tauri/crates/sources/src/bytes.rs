// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! One way to reach a source's bytes, wherever they are: a folder on this computer (through the
//! disk gate) or a cloud store, share or server. Paths are relative to the source's root with `/`
//! between names. Remote bytes go through a block cache on this computer (1 MB blocks in a folder
//! per source, kept under a size limit, the oldest going first), so a preview opened twice is
//! fetched once.
use std::{
    future::Future,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
};

use files::{disk::CheckedDir, Access};
use serde::{Deserialize, Serialize};

use crate::{millis, store, Origin, Source, SourceError, SourceResult};

pub type Boxed<'a, T> = Pin<Box<dyn Future<Output = SourceResult<T>> + Send + 'a>>;

const BLOCK: u64 = 1024 * 1024;
const CACHE_MOST: u64 = 4 * 1024 * 1024 * 1024;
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

pub struct Local {
    root: PathBuf,
}

impl Local {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    fn split(&self, path: &str) -> SourceResult<(CheckedDir, std::ffi::OsString)> {
        let full = store::absolute(&self.root, path)?;
        let parent = full
            .parent()
            .ok_or_else(|| SourceError::Invalid("That's the top of the drive.".into()))?;
        let name = full
            .file_name()
            .ok_or_else(|| SourceError::Invalid("That path names nothing.".into()))?
            .to_owned();
        Ok((CheckedDir::open_for_files(parent, Access::Read)?, name))
    }
}

fn joined(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

impl ByteProvider for Local {
    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat> {
        Box::pin(async move {
            let full = store::absolute(&self.root, path)?;
            let meta = files::disk::fs_files::metadata(&full)?;
            Ok(Stat {
                path: path.to_owned(),
                name: store::name_of(path).to_owned(),
                folder: meta.is_dir(),
                size: meta.len(),
                modified: millis(meta.modified().ok()),
                etag: None,
                online_only: files::disk::placeholder(&meta),
            })
        })
    }

    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>> {
        Box::pin(async move {
            let dir =
                CheckedDir::open_for_files(&store::absolute(&self.root, path)?, Access::Read)?;
            let items = dir.read_dir()?;
            Ok(items
                .into_iter()
                .map(|item| {
                    let name = item.name.to_string_lossy().into_owned();
                    Stat {
                        path: joined(path, &name),
                        folder: item.kind == files::disk::ItemKind::Dir,
                        size: item.len,
                        modified: millis(item.modified),
                        etag: None,
                        online_only: files::disk::placeholder_flags(item.flags),
                        name,
                    }
                })
                .collect())
        })
    }

    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>> {
        Box::pin(async move {
            let (dir, name) = self.split(path)?;
            let mut file = dir.open_file(&name)?;
            file.seek(SeekFrom::Start(offset))?;
            let mut bytes = Vec::new();
            file.take(len.min(READ_MOST)).read_to_end(&mut bytes)?;
            Ok(bytes)
        })
    }

    fn remote(&self) -> bool {
        false
    }
}

pub struct Cached {
    inner: Arc<dyn ByteProvider>,
    cache: PathBuf,
    source: String,
}

impl Cached {
    pub fn new(inner: Arc<dyn ByteProvider>, cache: &Path, source: &str) -> Self {
        Self {
            inner,
            cache: cache.to_path_buf(),
            source: source.to_owned(),
        }
    }

    fn block_path(&self, path: &str, version: &str, block: u64) -> PathBuf {
        let name = blake3::hash(format!("{path}\0{version}\0{block}").as_bytes())
            .to_hex()
            .to_string();
        self.cache.join(&self.source).join(&name[..2]).join(name)
    }

    fn trim(&self) {
        let inside = |folder: &Path| -> Vec<PathBuf> {
            files::fs::read_dir(folder)
                .map(|found| found.flatten().map(|entry| entry.path()).collect())
                .unwrap_or_default()
        };
        let mut blocks = Vec::new();
        let mut total = 0u64;
        for file in inside(&self.cache)
            .iter()
            .flat_map(|source| inside(source))
            .flat_map(|shard| inside(&shard))
        {
            if let Ok(meta) = files::fs::metadata(&file) {
                total += meta.len();
                blocks.push((meta.modified().ok(), meta.len(), file));
            }
        }
        if total <= CACHE_MOST {
            return;
        }
        blocks.sort_by_key(|(modified, _, _)| *modified);
        for (_, size, path) in blocks {
            if total <= CACHE_MOST * 3 / 4 {
                break;
            }
            if files::fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
            }
        }
    }
}

impl ByteProvider for Cached {
    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat> {
        self.inner.stat(path)
    }

    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>> {
        self.inner.list(path)
    }

    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>> {
        Box::pin(async move {
            let stat = self.inner.stat(path).await?;
            let version = stat
                .etag
                .clone()
                .unwrap_or_else(|| format!("{}:{}", stat.size, stat.modified));
            let end = (offset + len.min(READ_MOST)).min(stat.size);
            let mut out = Vec::with_capacity((end.saturating_sub(offset)) as usize);
            let mut block = offset / BLOCK;
            let mut fetched = false;
            while block * BLOCK < end {
                let at = self.block_path(path, &version, block);
                let start = block * BLOCK;
                let length = BLOCK.min(stat.size - start);
                let kept = files::fs::read(&at).ok();
                let bytes = match kept.filter(|bytes| bytes.len() as u64 == length) {
                    Some(bytes) => bytes,
                    None => {
                        let bytes = self.inner.read_range(path, start, length).await?;
                        // Half a block would be taken for the whole one next time.
                        if bytes.len() as u64 == length {
                            if let Some(folder) = at.parent() {
                                let _ = files::fs::create_dir_all(folder);
                            }
                            let _ = files::fs::write(&at, &bytes);
                            fetched = true;
                        }
                        bytes
                    }
                };
                let from = if block == offset / BLOCK {
                    (offset - block * BLOCK) as usize
                } else {
                    0
                };
                let until = ((end - block * BLOCK) as usize).min(bytes.len());
                if from < until {
                    out.extend_from_slice(&bytes[from..until]);
                }
                block += 1;
            }
            if fetched {
                self.trim();
            }
            Ok(out)
        })
    }
}

pub fn provider_for(source: &Source, cache: &Path) -> SourceResult<Arc<dyn ByteProvider>> {
    let inner = direct_provider_for(source)?;
    if inner.remote() {
        Ok(Arc::new(Cached::new(inner, cache, &source.id.0)))
    } else {
        Ok(inner)
    }
}

pub fn direct_provider_for(source: &Source) -> SourceResult<Arc<dyn ByteProvider>> {
    Ok(match &source.origin {
        Origin::Local { path, .. } => Arc::new(Local::new(path)),
        Origin::Cloud { .. } => Arc::new(crate::cloud::CloudProvider::for_source(source)?),
    })
}

/// Reads `len` bytes from `offset`, asking again until they are all here, since one answer holds at
/// most `READ_MOST`. Ends early only where the file does.
pub async fn read_whole(
    provider: &dyn ByteProvider,
    path: &str,
    offset: u64,
    len: u64,
) -> SourceResult<Vec<u8>> {
    let mut bytes = Vec::new();
    while (bytes.len() as u64) < len {
        let at = bytes.len() as u64;
        let more = provider.read_range(path, offset + at, len - at).await?;
        if more.is_empty() {
            break;
        }
        bytes.extend_from_slice(&more);
    }
    Ok(bytes)
}

pub async fn sampled_id(
    provider: &dyn ByteProvider,
    path: &str,
    size: u64,
) -> SourceResult<String> {
    const WHOLE_UP_TO: u64 = 100 * 1024;
    const EDGE: u64 = 8 * 1024;
    const SAMPLE: u64 = 10 * 1024;
    let mut hasher = blake3::Hasher::new();
    hasher.update(&size.to_le_bytes());
    if size <= WHOLE_UP_TO {
        hasher.update(&provider.read_range(path, 0, size).await?);
    } else {
        hasher.update(&provider.read_range(path, 0, EDGE).await?);
        let body = size - 2 * EDGE;
        let step = body / 5;
        for n in 1..=4u64 {
            let at = (EDGE + step * n).min(size - EDGE - SAMPLE);
            hasher.update(&provider.read_range(path, at, SAMPLE).await?);
        }
        hasher.update(&provider.read_range(path, size - EDGE, EDGE).await?);
    }
    Ok(hasher.finalize().to_hex()[..32].to_owned())
}

use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, LazyLock, Once};
use std::time::{Duration, SystemTime};

use serde::Serialize;

use super::{damaged, Scratch};
use crate::server_api::{Server, ServerError};

const KEPT: usize = 6;
pub(crate) const MOST_READ: u64 = 32 * 1024 * 1024;

pub(crate) struct OpenMedia {
    key: String,
    file: Scratch,
    version: u64,
    len: u64,
}

#[derive(Serialize)]
pub(crate) struct MediaInfo {
    pub version: u64,
    pub size: u64,
}

static OPEN: LazyLock<tokio::sync::Mutex<Vec<Arc<OpenMedia>>>> =
    LazyLock::new(|| tokio::sync::Mutex::new(Vec::new()));

static SWEPT: Once = Once::new();
const STALE: Duration = Duration::from_secs(24 * 60 * 60);

fn sweep_stale() {
    SWEPT.call_once(|| {
        let Some(dir) = Scratch::new()
            .ok()
            .and_then(|scratch| scratch.0.parent().map(|dir| dir.to_path_buf()))
        else {
            return;
        };
        let Ok(entries) = misty_core::files::fs::read_dir(&dir) else {
            return;
        };
        let now = SystemTime::now();
        for entry in entries.flatten() {
            let path = entry.path();
            let old = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|modified| now.duration_since(modified).is_ok_and(|age| age > STALE));
            if old
                && path
                    .extension()
                    .is_some_and(|extension| extension == "part" || extension == "sealed")
            {
                let _ = misty_core::files::fs::remove_file(&path);
            }
        }
    });
}

fn cache_key(space: &str, id: &str, version: u64) -> String {
    format!("{space}/{id}/{version}")
}

async fn kept(key: &str) -> Option<Arc<OpenMedia>> {
    let mut open = OPEN.lock().await;
    let found = open.iter().position(|media| media.key == key)?;
    let media = open.remove(found);
    open.push(media.clone());
    Some(media)
}

pub(crate) async fn open(
    server: &Server,
    space: &str,
    id: &str,
    version: Option<u64>,
    most: u64,
) -> Result<Arc<OpenMedia>, ServerError> {
    let version = match version.filter(|version| *version > 0) {
        Some(version) => version,
        None => super::get_wire(server, space, id).await?.current_version,
    };
    let key = cache_key(space, id, version);
    sweep_stale();
    if let Some(media) = kept(&key).await {
        return Ok(media);
    }
    let file = Scratch::new().map_err(damaged)?;
    let len = super::download(server, space, id, Some(version), &file.0, most).await?;
    let media = Arc::new(OpenMedia {
        key: key.clone(),
        file,
        version,
        len,
    });
    let mut open = OPEN.lock().await;
    if let Some(found) = open.iter().find(|media| media.key == key) {
        return Ok(found.clone());
    }
    open.push(media.clone());
    while open.len() > KEPT {
        open.remove(0);
    }
    Ok(media)
}

pub(crate) fn info(media: &OpenMedia) -> MediaInfo {
    MediaInfo {
        version: media.version,
        size: media.len,
    }
}

pub(crate) async fn read(
    media: Arc<OpenMedia>,
    offset: u64,
    length: u64,
) -> Result<Vec<u8>, ServerError> {
    let length = length.min(MOST_READ);
    tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        if offset >= media.len {
            return Ok(Vec::new());
        }
        let mut file =
            misty_core::files::fs::File::open(&media.file.0).map_err(|error| error.to_string())?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        file.take(length.min(media.len - offset))
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        Ok(bytes)
    })
    .await
    .map_err(damaged)?
    .map_err(damaged)
}

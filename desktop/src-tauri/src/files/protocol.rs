use std::{
    borrow::Cow,
    io::{self, Cursor, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};

#[cfg(target_os = "macos")]
use std::sync::{Condvar, Mutex};

use sha2::{Digest, Sha256};
use tauri::{
    http::{header, Request, Response, StatusCode},
    UriSchemeContext, UriSchemeResponder, Wry,
};

use ::files::disk::{fs_files, CheckedFile as File};
use sources::bytes::{read_whole, ByteProvider};

use super::thumbnail_cache::ThumbnailCache;
use crate::app::trusted_windows::asset_protocol::{app_origin, requested_path, single_range};

pub const SCHEME: &str = "misty-disk";

const CONTENT_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";
const RANGE_CHUNK: u64 = 1000 * 1024;
const MAX_THUMBNAIL_SOURCE: u64 = 64 * 1024 * 1024;
const SMALL_ORIGINAL: u64 = 512 * 1024;
const WHOLE_ANY: u64 = 8 * 1024 * 1024;
const WHOLE_PICTURE: u64 = 64 * 1024 * 1024;

type Served = Response<Cow<'static, [u8]>>;

static THUMBNAILS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
#[cfg(target_os = "macos")]
static QUICK_LOOK: Turns = Turns::new(2);

#[cfg(target_os = "macos")]
struct Turns {
    busy: Mutex<usize>,
    freed: Condvar,
    most: usize,
}

#[cfg(target_os = "macos")]
struct Turn(&'static Turns);

#[cfg(target_os = "macos")]
impl Turns {
    const fn new(most: usize) -> Self {
        Self {
            busy: Mutex::new(0),
            freed: Condvar::new(),
            most,
        }
    }

    fn take(&'static self) -> Turn {
        let mut busy = self
            .busy
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while *busy >= self.most {
            busy = self
                .freed
                .wait(busy)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        *busy += 1;
        Turn(self)
    }
}

#[cfg(target_os = "macos")]
impl Drop for Turn {
    fn drop(&mut self) {
        let mut busy = self
            .0
            .busy
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *busy = busy.saturating_sub(1);
        self.0.freed.notify_one();
    }
}

pub fn handle(
    context: UriSchemeContext<'_, Wry>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    let origin = app_origin(&app);
    if !crate::browser::app_windows::is_person_window(context.webview_label()) {
        responder.respond(status(StatusCode::FORBIDDEN, &origin));
        return;
    }
    let foreign = request
        .headers()
        .get(header::ORIGIN)
        .is_some_and(|seen| seen.to_str().map_or(true, |seen| seen != origin));
    if foreign {
        responder.respond(status(StatusCode::FORBIDDEN, &origin));
        return;
    }
    let Some((asked, wanted)) = requested(request.uri()) else {
        responder.respond(status(StatusCode::FORBIDDEN, &origin));
        return;
    };
    let thumbnails = ThumbnailCache::of(&app);
    tauri::async_runtime::spawn(async move {
        let _turn = match wanted {
            Wanted::Thumbnail(_) | Wanted::Frame(..) => THUMBNAILS.acquire().await.ok(),
            Wanted::File => None,
        };
        let failed_origin = origin.clone();
        let response = tokio::task::spawn_blocking(move || {
            serve(&request, asked, wanted, &origin, thumbnails.as_ref())
                .unwrap_or_else(|code| status(code, &origin))
        })
        .await
        .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR, &failed_origin));
        responder.respond(response);
    });
}

fn status(code: StatusCode, origin: &str) -> Served {
    Response::builder()
        .status(code)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
        .body(Cow::Borrowed(&[][..]))
        .expect("static response")
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Wanted {
    Thumbnail(u32),
    Frame(u32, u8),
    File,
}

#[derive(Debug, PartialEq)]
enum Asked {
    Disk(PathBuf),
    /// A file of a place in Files, by the place's id and the file's path in it.
    Place {
        source: String,
        path: String,
    },
    /// A file in an archive on the disk, read without unpacking the rest.
    Packed {
        archive: PathBuf,
        item: String,
    },
}

fn requested(uri: &tauri::http::Uri) -> Option<(Asked, Wanted)> {
    let path = requested_path(uri.path())?;
    let query: Vec<(String, String)> = url::form_urlencoded::parse(uri.query()?.as_bytes())
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let value = |name: &str| {
        query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let path = path.as_ref().to_str()?;
    let asked = match (value("space"), value("source"), value("inside")) {
        (None, None, None) => Asked::Disk(super::asked_path(path).ok()?),
        (None, None, Some(item)) if value("kind") == Some("file") => {
            super::archive_look::named(item)?;
            Asked::Packed {
                archive: super::asked_path(path).ok()?,
                item: item.to_owned(),
            }
        }
        (None, Some(source), None) if !source.is_empty() && source.len() <= 128 => {
            let path = path.trim_start_matches('/');
            sources::store::plain_path(path).then(|| Asked::Place {
                source: source.to_owned(),
                path: path.to_owned(),
            })?
        }
        _ => return None,
    };
    let wanted = match value("kind")? {
        "thumbnail" => {
            let size = value("size")
                .and_then(|size| size.parse::<u32>().ok())
                .unwrap_or(256);
            Wanted::Thumbnail(size.clamp(16, 1024))
        }
        "file" => Wanted::File,
        "frame" => {
            let size = value("size")
                .and_then(|size| size.parse::<u32>().ok())
                .unwrap_or(256);
            let index = value("n").and_then(|n| n.parse::<u8>().ok()).unwrap_or(0);
            Wanted::Frame(size.clamp(16, 1024), index.min(9))
        }
        _ => return None,
    };
    Some((asked, wanted))
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn served_mime(path: &Path) -> Option<&'static str> {
    Some(match extension(path).as_str() {
        "png" | "apng" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "aif" | "aiff" => "audio/aiff",
        "pdf" => "application/pdf",
        _ => return None,
    })
}

fn not_found(error: io::Error) -> StatusCode {
    match error.kind() {
        io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
        _ => StatusCode::FORBIDDEN,
    }
}

enum Body {
    Disk(File),
    Place(Arc<dyn ByteProvider>, String),
    Packed(Arc<Vec<u8>>),
    Away,
}

struct Opened {
    body: Body,
    len: u64,
    named: PathBuf,
    key: Vec<u8>,
}

impl Opened {
    fn read(&mut self, start: u64, count: u64) -> io::Result<Vec<u8>> {
        match &mut self.body {
            Body::Disk(file) => {
                file.seek(SeekFrom::Start(start))?;
                let mut body = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
                Read::by_ref(file).take(count).read_to_end(&mut body)?;
                Ok(body)
            }
            Body::Place(provider, path) => {
                tauri::async_runtime::block_on(read_whole(&**provider, path, start, count))
                    .map_err(|error| io::Error::other(error.to_string()))
            }
            Body::Packed(bytes) => {
                let from = usize::try_from(start)
                    .unwrap_or(usize::MAX)
                    .min(bytes.len());
                let count = usize::try_from(count).unwrap_or(usize::MAX);
                let to = from.saturating_add(count).min(bytes.len());
                Ok(bytes[from..to].to_vec())
            }
            Body::Away => Err(io::Error::other(
                "Only in the cloud, so it isn't read for a thumbnail.",
            )),
        }
    }
}

fn open_place(source: &str, path: String) -> Result<Opened, StatusCode> {
    let (provider, stat, content) = crate::sources_app::items::provider_for_preview(source, &path)
        .map_err(|_| StatusCode::NOT_FOUND)?;
    if stat.folder || stat.online_only {
        return Err(StatusCode::NOT_FOUND);
    }
    let key = match content {
        Some(content) => format!("content\0{content}").into_bytes(),
        None => format!(
            "source\0{source}\0{path}\0{}\0{}\0{}",
            stat.etag.as_deref().unwrap_or(""),
            stat.modified,
            stat.size
        )
        .into_bytes(),
    };
    Ok(Opened {
        len: stat.size,
        named: PathBuf::from(&path),
        key,
        body: Body::Place(provider, path),
    })
}

fn open(asked: Asked, wanted: Wanted) -> Result<Opened, StatusCode> {
    let path = match asked {
        Asked::Disk(path) => path,
        Asked::Place { source, path } => return open_place(&source, path),
        Asked::Packed { archive, item } => {
            // Only what can be shown is worth reading an archive through for.
            served_mime(Path::new(&item)).ok_or(StatusCode::NOT_FOUND)?;
            let bytes = super::archive_look::file(&archive, &item).map_err(not_found)?;
            return Ok(Opened {
                len: bytes.len() as u64,
                named: PathBuf::from(item),
                key: Vec::new(),
                body: Body::Packed(bytes),
            });
        }
    };
    if wanted != Wanted::File {
        let own = fs_files::symlink_metadata(&path).map_err(not_found)?;
        if ::files::disk::placeholder(&own) {
            super::files_gate::stat(&path).map_err(not_found)?;
            let mut key = path.as_os_str().as_encoded_bytes().to_vec();
            key.push(0);
            key.extend(own.len().to_le_bytes());
            return Ok(Opened {
                body: Body::Away,
                len: own.len(),
                named: path,
                key,
            });
        }
    }
    let file = super::files_gate::open_read(&path).map_err(not_found)?;
    let meta = file.metadata().map_err(not_found)?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    let mut key = path.as_os_str().as_encoded_bytes().to_vec();
    key.push(0);
    key.extend(meta.len().to_le_bytes());
    key.extend(modified.to_le_bytes());
    Ok(Opened {
        body: Body::Disk(file),
        len: meta.len(),
        named: path,
        key,
    })
}

fn serve(
    request: &Request<Vec<u8>>,
    asked: Asked,
    wanted: Wanted,
    origin: &str,
    thumbnails: Option<&ThumbnailCache>,
) -> Result<Served, StatusCode> {
    let mut opened = open(asked, wanted)?;
    let base = Response::builder()
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    match wanted {
        Wanted::Thumbnail(size) => {
            let (body, mime) = small_original(&mut opened, size)
                .or_else(|| cached_thumbnail(&mut opened, size, thumbnails))
                .ok_or(StatusCode::NOT_FOUND)?;
            base.header(
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            )
            .header(header::CONTENT_TYPE, mime)
            .header(header::CONTENT_SECURITY_POLICY, CONTENT_CSP)
            .header(header::CONTENT_LENGTH, body.len())
            .body(Cow::Owned(body))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
        }
        Wanted::Frame(size, index) => {
            let (body, mime) =
                cached_frame(&mut opened, size, index, thumbnails).ok_or(StatusCode::NOT_FOUND)?;
            base.header(
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            )
            .header(header::CONTENT_TYPE, mime)
            .header(header::CONTENT_SECURITY_POLICY, CONTENT_CSP)
            .header(header::CONTENT_LENGTH, body.len())
            .body(Cow::Owned(body))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
        }
        Wanted::File => {
            let base = base.header(header::CACHE_CONTROL, "no-store");
            let mime = served_mime(&opened.named).ok_or(StatusCode::NOT_FOUND)?;
            let base = if mime == "application/pdf" {
                base
            } else {
                base.header(header::CONTENT_SECURITY_POLICY, CONTENT_CSP)
            };
            let range = request
                .headers()
                .get(header::RANGE)
                .and_then(|value| value.to_str().ok());
            file(&mut opened, mime, range, base)
        }
    }
}

/// A small picture of an item on this disk, for another of the person's devices.
pub(crate) fn thumbnail_of(
    app: Option<&tauri::AppHandle>,
    path: &Path,
    size: u32,
) -> Option<(Vec<u8>, &'static str)> {
    let mut opened = open(Asked::Disk(path.to_path_buf()), Wanted::Thumbnail(size)).ok()?;
    let cache = app.and_then(ThumbnailCache::of);
    small_original(&mut opened, size)
        .or_else(|| cached_thumbnail(&mut opened, size, cache.as_ref()))
}

fn small_original(opened: &mut Opened, size: u32) -> Option<(Vec<u8>, &'static str)> {
    if opened.len > SMALL_ORIGINAL {
        return None;
    }
    let body = opened.read(0, opened.len).ok()?;
    let mime = picture_mime(&body)?;
    let (width, height) = image::ImageReader::new(Cursor::new(&body))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    let most = size.saturating_mul(2);
    (width <= most && height <= most).then_some((body, mime))
}

fn cached_thumbnail(
    opened: &mut Opened,
    size: u32,
    cache: Option<&ThumbnailCache>,
) -> Option<(Vec<u8>, &'static str)> {
    let Some(cache) = cache else {
        return thumbnail(opened, size);
    };
    let kept = cache.dir.join(thumbnail_name(&opened.key, size));
    if let Ok(body) = ::files::fs::read(&kept) {
        if let Some(mime) = picture_mime(&body) {
            cache.touched(&kept);
            return Some((body, mime));
        }
    }
    let (body, mime) = thumbnail(opened, size)?;
    let partial = kept.with_extension(format!("{}.part", std::process::id()));
    let saved = ::files::fs::create_dir_all(&cache.dir)
        .and_then(|()| ::files::fs::write(&partial, &body))
        .and_then(|()| ::files::fs::rename(&partial, &kept));
    if saved.is_ok() {
        cache.added(body.len() as u64);
    } else {
        let _ = ::files::fs::remove_file(&partial);
    }
    Some((body, mime))
}

#[cfg(not(target_os = "macos"))]
fn cached_frame(
    _opened: &mut Opened,
    _size: u32,
    _index: u8,
    _cache: Option<&ThumbnailCache>,
) -> Option<(Vec<u8>, &'static str)> {
    None
}

#[cfg(target_os = "macos")]
fn cached_frame(
    opened: &mut Opened,
    size: u32,
    index: u8,
    cache: Option<&ThumbnailCache>,
) -> Option<(Vec<u8>, &'static str)> {
    // The system reads a frame from a file on this disk.
    if matches!(opened.body, Body::Place(..) | Body::Packed(_)) {
        return None;
    }
    let mut key = opened.key.clone();
    key.extend(b"\0frame");
    key.push(index);
    let kept = cache.map(|cache| cache.dir.join(thumbnail_name(&key, size)));
    if let Some(kept) = &kept {
        if let Ok(body) = ::files::fs::read(kept) {
            if let Some(mime) = picture_mime(&body) {
                return Some((body, mime));
            }
        }
    }
    let made = {
        let _turn = QUICK_LOOK.take();
        super::video_frames::frame(&opened.named, index, size)?
    };
    if let (Some(cache), Some(kept)) = (cache, kept) {
        let partial = kept.with_extension(format!("{}.part", std::process::id()));
        let saved = ::files::fs::create_dir_all(&cache.dir)
            .and_then(|()| ::files::fs::write(&partial, &made.0))
            .and_then(|()| ::files::fs::rename(&partial, &kept));
        if saved.is_ok() {
            cache.added(made.0.len() as u64);
        } else {
            let _ = ::files::fs::remove_file(&partial);
        }
    }
    Some(made)
}

fn thumbnail_name(key: &[u8], size: u32) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key);
    hasher.update([0]);
    hasher.update(size.to_le_bytes());
    hex::encode(hasher.finalize())
}

fn picture_mime(body: &[u8]) -> Option<&'static str> {
    if body.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if body.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

fn decoded(bytes: &[u8], size: u32) -> Option<(Vec<u8>, &'static str)> {
    let picture = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let small = if picture.width() > size || picture.height() > size {
        picture.thumbnail(size, size)
    } else {
        picture
    };
    let mut body = Cursor::new(Vec::new());
    if small.color().has_alpha() {
        small.write_to(&mut body, image::ImageFormat::Png).ok()?;
        Some((body.into_inner(), "image/png"))
    } else {
        image::DynamicImage::ImageRgb8(small.to_rgb8())
            .write_to(&mut body, image::ImageFormat::Jpeg)
            .ok()?;
        Some((body.into_inner(), "image/jpeg"))
    }
}

#[cfg(target_os = "macos")]
fn quick_look(opened: &Opened, size: u32) -> Option<(Vec<u8>, &'static str)> {
    let path = opened.named.as_path();
    match opened.body {
        Body::Disk(_) => {
            let (folder, name) = super::files_gate::parent(path, ::files::Access::Read).ok()?;
            if !folder.metadata(&name).ok()?.is_file() {
                return None;
            }
        }
        Body::Place(..) | Body::Packed(_) => return None,
        Body::Away => {}
    }
    let _turn = QUICK_LOOK.take();
    super::quick_look_thumbnail::thumbnail(path, size)
}

fn thumbnail(opened: &mut Opened, size: u32) -> Option<(Vec<u8>, &'static str)> {
    if opened.len <= MAX_THUMBNAIL_SOURCE {
        if let Ok(bytes) = opened.read(0, opened.len) {
            #[cfg(target_os = "macos")]
            if let Some(made) = super::system_thumbnail::thumbnail(&bytes, size) {
                return Some(made);
            }
            if let Some(made) = decoded(&bytes, size) {
                return Some(made);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        quick_look(opened, size)
    }
    #[cfg(windows)]
    {
        let path = opened.named.as_path();
        if !matches!(opened.body, Body::Disk(_)) {
            return None;
        }
        let (folder, name) = super::files_gate::parent(path, ::files::Access::Read).ok()?;
        if !folder.metadata(&name).ok()?.is_file() {
            return None;
        }
        super::shell_thumbnail::thumbnail(path, size)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        None
    }
}

fn is_media(mime: &str) -> bool {
    mime.starts_with("video/") || mime.starts_with("audio/")
}

fn file(
    opened: &mut Opened,
    mime: &'static str,
    range: Option<&str>,
    base: tauri::http::response::Builder,
) -> Result<Served, StatusCode> {
    let length = opened.len;
    let base = base
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes");
    let (start, end) = match range {
        None if length <= WHOLE_ANY || (!is_media(mime) && length <= WHOLE_PICTURE) => {
            let body = opened
                .read(0, length)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            return base
                .header(header::CONTENT_LENGTH, body.len())
                .body(Cow::Owned(body))
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR);
        }
        None if is_media(mime) => (0, length - 1),
        None => return Err(StatusCode::PAYLOAD_TOO_LARGE),
        Some(range) => match single_range(range, length) {
            Some(found) => found,
            None => {
                return base
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{length}"))
                    .body(Cow::Borrowed(&[][..]))
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
            }
        },
    };
    let end = end.min(start.saturating_add(RANGE_CHUNK * 8) - 1);
    let count = end - start + 1;
    let body = opened
        .read(start, count)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if body.is_empty() {
        return Err(StatusCode::RANGE_NOT_SATISFIABLE);
    }
    let end = start + body.len() as u64 - 1;
    base.status(StatusCode::PARTIAL_CONTENT)
        .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "content-range")
        .header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{length}"),
        )
        .header(header::CONTENT_LENGTH, body.len())
        .body(Cow::Owned(body))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri(text: &str) -> tauri::http::Uri {
        text.parse().unwrap()
    }

    #[test]
    fn a_request_names_an_absolute_path_and_what_is_wanted() {
        assert_eq!(
            requested(&uri(
                "misty-disk://localhost/%2FUsers%2Fme%2Fa%20b.png?kind=thumbnail&size=96&v=3"
            )),
            Some((
                Asked::Disk(PathBuf::from("/Users/me/a b.png")),
                Wanted::Thumbnail(96)
            ))
        );
        assert_eq!(
            requested(&uri(
                "http://misty-disk.localhost/%2FUsers%2Fme%2Fclip.mov?v=1&kind=file"
            ))
            .map(|(_, wanted)| wanted),
            Some(Wanted::File)
        );
        assert_eq!(
            requested(&uri(
                "misty-disk://localhost/%2Fa.png?kind=thumbnail&size=99999"
            ))
            .map(|(_, wanted)| wanted),
            Some(Wanted::Thumbnail(1024))
        );
        assert!(requested(&uri("misty-disk://localhost/%2FUsers%2Fme%2Fa.png")).is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2FUsers%2Fme%2Fa.png?kind=page"
        ))
        .is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2Fa%2F..%2Fetc%2Fpasswd?kind=file"
        ))
        .is_none());
        assert!(requested(&uri("misty-disk://localhost/relative.png?kind=file")).is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2FDesign%2Fa.png?kind=thumbnail&size=96&space=spc_1"
        ))
        .is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2FDesign%2F..%2Fa.png?kind=file&space=spc_1"
        ))
        .is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2FDesign%2Fa.png?kind=file&space="
        ))
        .is_none());
        assert_eq!(
            requested(&uri(
                "misty-disk://localhost/%2FPhotos%2Fa.jpg?kind=thumbnail&size=96&source=src_1"
            ))
            .map(|(asked, _)| asked),
            Some(Asked::Place {
                source: "src_1".into(),
                path: "Photos/a.jpg".into()
            })
        );
        assert!(requested(&uri(
            "misty-disk://localhost/%2FPhotos%2F..%2Fa.jpg?kind=file&source=src_1"
        ))
        .is_none());
        assert!(requested(&uri("misty-disk://localhost/%2Fa.jpg?kind=file&source=")).is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2Fa.jpg?kind=file&source=src_1&space=spc_1"
        ))
        .is_none());
        assert_eq!(
            requested(&uri(
                "misty-disk://localhost/%2Fme%2Fa.zip?kind=file&inside=Photos%2Fb.png"
            ))
            .map(|(asked, _)| asked),
            Some(Asked::Packed {
                archive: PathBuf::from("/me/a.zip"),
                item: "Photos/b.png".into()
            })
        );
        for refused in [
            "misty-disk://localhost/%2Fme%2Fa.zip?kind=file&inside=..%2Fb.png",
            "misty-disk://localhost/%2Fme%2Fa.zip?kind=file&inside=%2Fb.png",
            "misty-disk://localhost/%2Fme%2Fa.zip?kind=thumbnail&inside=b.png",
            "misty-disk://localhost/%2Fa.zip?kind=file&inside=b.png&source=src_1",
        ] {
            assert!(requested(&uri(refused)).is_none(), "{refused}");
        }
    }

    #[test]
    fn a_kept_thumbnail_is_named_for_its_image_and_size_and_never_by_its_path() {
        let key = b"/Users/me/misty-thumb-name.png\0".to_vec();
        let small = thumbnail_name(&key, 96);
        assert_eq!(small, thumbnail_name(&key, 96));
        assert_ne!(small, thumbnail_name(&key, 256));
        assert!(!small.contains("misty-thumb-name"));
        assert_eq!(picture_mime(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(picture_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(picture_mime(b"<svg"), None);
    }

    #[test]
    fn only_pictures_media_and_pdfs_are_served_whole() {
        assert_eq!(
            served_mime(Path::new("/a/Clip.MOV")),
            Some("video/quicktime")
        );
        assert_eq!(
            served_mime(Path::new("/a/book.pdf")),
            Some("application/pdf")
        );
        assert_eq!(served_mime(Path::new("/a/page.html")), None);
        assert_eq!(served_mime(Path::new("/a/script.js")), None);
        assert!(is_media("video/mp4") && !is_media("application/pdf"));
    }
}

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod serve_tests;

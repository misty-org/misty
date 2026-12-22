use std::{
    borrow::Cow,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use tauri::{
    http::{header, Request, Response, StatusCode},
    UriSchemeContext, UriSchemeResponder, Wry,
};

use ::files::disk::CheckedFile as File;

use crate::app::trusted_windows::asset_protocol::{app_origin, requested_path, single_range};

pub const SCHEME: &str = "misty-disk";

const CONTENT_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";
const RANGE_CHUNK: u64 = 1000 * 1024;
const WHOLE_ANY: u64 = 8 * 1024 * 1024;
const WHOLE_PICTURE: u64 = 64 * 1024 * 1024;

type Served = Response<Cow<'static, [u8]>>;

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
    let Some(path) = requested(request.uri()) else {
        responder.respond(status(StatusCode::FORBIDDEN, &origin));
        return;
    };
    tauri::async_runtime::spawn(async move {
        let failed_origin = origin.clone();
        let response = tokio::task::spawn_blocking(move || {
            serve(&request, path, &origin).unwrap_or_else(|code| status(code, &origin))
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

fn requested(uri: &tauri::http::Uri) -> Option<PathBuf> {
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
    if value("space").is_some() || value("source").is_some() || value("kind")? != "file" {
        return None;
    }
    super::asked_path(path.as_ref().to_str()?).ok()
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

struct Opened {
    file: File,
    len: u64,
}

impl Opened {
    fn read(&mut self, start: u64, count: u64) -> io::Result<Vec<u8>> {
        self.file.seek(SeekFrom::Start(start))?;
        let mut body = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
        Read::by_ref(&mut self.file)
            .take(count)
            .read_to_end(&mut body)?;
        Ok(body)
    }
}

fn serve(request: &Request<Vec<u8>>, path: PathBuf, origin: &str) -> Result<Served, StatusCode> {
    let mime = served_mime(&path).ok_or(StatusCode::NOT_FOUND)?;
    let read = super::gated::open_read(&path).map_err(not_found)?;
    let len = read.metadata().map_err(not_found)?.len();
    let mut opened = Opened { file: read, len };
    let base = Response::builder()
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store");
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
    fn a_request_names_an_absolute_path_and_a_file() {
        assert_eq!(
            requested(&uri(
                "http://misty-disk.localhost/%2FUsers%2Fme%2Fclip.mov?v=1&kind=file"
            )),
            Some(PathBuf::from("/Users/me/clip.mov"))
        );
        assert!(requested(&uri("misty-disk://localhost/%2FUsers%2Fme%2Fa.png")).is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2FUsers%2Fme%2Fa.png?kind=thumbnail&size=96"
        ))
        .is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2Fa%2F..%2Fetc%2Fpasswd?kind=file"
        ))
        .is_none());
        assert!(requested(&uri("misty-disk://localhost/relative.png?kind=file")).is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2FDesign%2Fa.png?kind=file&space=spc_1"
        ))
        .is_none());
        assert!(requested(&uri(
            "misty-disk://localhost/%2FPhotos%2Fa.jpg?kind=file&source=src_1"
        ))
        .is_none());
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

//! The person's own files on this computer, for previews: `misty-disk://` addresses that only a
//! person's window of Misty may load.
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
            serve(&request, &path, &origin).unwrap_or_else(|code| status(code, &origin))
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

/// The file an address names. One that names anything else, such as a Space or another place, is
/// refused rather than read as a path on this disk.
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
    let elsewhere = ["space", "source", "inside"]
        .iter()
        .any(|name| value(name).is_some());
    if elsewhere || value("kind") != Some("file") {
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

fn serve(request: &Request<Vec<u8>>, path: &Path, origin: &str) -> Result<Served, StatusCode> {
    let opened = super::files_gate::open_read(path).map_err(not_found)?;
    let length = opened.metadata().map_err(not_found)?.len();
    let mime = served_mime(path).ok_or(StatusCode::NOT_FOUND)?;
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
    file(opened, length, mime, range, base)
}

fn read(file: &mut File, start: u64, count: u64) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(start))?;
    let mut body = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    Read::by_ref(file).take(count).read_to_end(&mut body)?;
    Ok(body)
}

fn is_media(mime: &str) -> bool {
    mime.starts_with("video/") || mime.starts_with("audio/")
}

fn file(
    mut opened: File,
    length: u64,
    mime: &'static str,
    range: Option<&str>,
    base: tauri::http::response::Builder,
) -> Result<Served, StatusCode> {
    let base = base
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes");
    let (start, end) = match range {
        None if length <= WHOLE_ANY || (!is_media(mime) && length <= WHOLE_PICTURE) => {
            let body =
                read(&mut opened, 0, length).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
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
    let body = read(&mut opened, start, count).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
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
    fn a_request_names_an_absolute_path_of_a_file_on_this_disk() {
        assert_eq!(
            requested(&uri(
                "misty-disk://localhost/%2FUsers%2Fme%2Fa%20b.png?kind=file&v=3"
            )),
            Some(PathBuf::from("/Users/me/a b.png"))
        );
        assert_eq!(
            requested(&uri(
                "http://misty-disk.localhost/%2FUsers%2Fme%2Fclip.mov?v=1&kind=file"
            )),
            Some(PathBuf::from("/Users/me/clip.mov"))
        );
        for refused in [
            "misty-disk://localhost/%2FUsers%2Fme%2Fa.png",
            "misty-disk://localhost/%2FUsers%2Fme%2Fa.png?kind=page",
            "misty-disk://localhost/%2FUsers%2Fme%2Fa.png?kind=thumbnail&size=96",
            "misty-disk://localhost/%2Fa%2F..%2Fetc%2Fpasswd?kind=file",
            "misty-disk://localhost/relative.png?kind=file",
            "misty-disk://localhost/%2FDesign%2Fa.png?kind=file&space=spc_1",
            "misty-disk://localhost/%2FDesign%2Fa.png?kind=file&space=",
            "misty-disk://localhost/%2FPhotos%2Fa.jpg?kind=file&source=src_1",
            "misty-disk://localhost/%2Fa.jpg?kind=file&source=",
            "misty-disk://localhost/%2Fme%2Fa.zip?kind=file&inside=b.png",
        ] {
            assert!(requested(&uri(refused)).is_none(), "{refused}");
        }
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

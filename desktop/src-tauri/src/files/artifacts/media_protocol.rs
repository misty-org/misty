use std::borrow::Cow;

use tauri::{
    http::{header, Request, Response, StatusCode},
    Runtime, UriSchemeContext, UriSchemeResponder,
};

use crate::app::trusted_windows::asset_protocol::{app_origin, single_range};

pub const SCHEME: &str = "misty-media";

const MOST_MEDIA: u64 = 2 * 1024 * 1024 * 1024;
const MOST_ANSWER: u64 = 4 * 1024 * 1024;
const CONTENT_CSP: &str = "default-src 'none'; sandbox";

type Served = Response<Cow<'static, [u8]>>;

struct Asked {
    space: String,
    artifact: String,
    version: u64,
    mime: String,
}

fn safe(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn served_mime(asked: &str) -> Option<String> {
    let (kind, rest) = asked.split_once('/')?;
    let plain = matches!(kind, "video" | "audio" | "image")
        && !rest.is_empty()
        && rest.len() <= 40
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '+'));
    (plain && asked != "image/svg+xml").then(|| asked.to_owned())
}

fn asked(uri: &tauri::http::Uri) -> Option<Asked> {
    let path = percent_encoding::percent_decode_str(uri.path())
        .decode_utf8()
        .ok()?;
    let mut parts = path.trim_matches('/').split('/');
    let space = parts.next()?.to_owned();
    let artifact = parts.next()?.to_owned();
    let version = parts
        .next()?
        .parse::<u64>()
        .ok()
        .filter(|version| *version > 0)?;
    if parts.next().is_some() || !safe(&space) || !safe(&artifact) {
        return None;
    }
    let mime = url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes())
        .find(|(key, _)| key == "type")
        .and_then(|(_, value)| served_mime(&value))?;
    Some(Asked {
        space,
        artifact,
        version,
        mime,
    })
}

fn status(code: StatusCode, origin: &str) -> Served {
    Response::builder()
        .status(code)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
        .body(Cow::Borrowed(&[][..]))
        .expect("static response")
}

pub fn handle<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let origin = app_origin(context.app_handle());
    if !crate::browser::app_windows::is_person_window(context.webview_label()) {
        responder.respond(status(StatusCode::FORBIDDEN, &origin));
        return;
    }
    let foreign = request
        .headers()
        .get(header::ORIGIN)
        .is_some_and(|seen| seen.to_str().map_or(true, |seen| seen != origin));
    let Some(asked) = asked(request.uri()).filter(|_| !foreign) else {
        responder.respond(status(StatusCode::FORBIDDEN, &origin));
        return;
    };
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    tauri::async_runtime::spawn(async move {
        let answer = serve(asked, range, &origin)
            .await
            .unwrap_or_else(|code| status(code, &origin));
        responder.respond(answer);
    });
}

async fn serve(asked: Asked, range: Option<String>, origin: &str) -> Result<Served, StatusCode> {
    let server = crate::server_api::active().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let media = super::media::open(
        &server,
        &asked.space,
        &asked.artifact,
        Some(asked.version),
        MOST_MEDIA,
    )
    .await
    .map_err(|_| StatusCode::NOT_FOUND)?;
    let length = super::media::info(&media).size;
    let base = Response::builder()
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_SECURITY_POLICY, CONTENT_CSP)
        .header(header::CONTENT_TYPE, asked.mime.as_str())
        .header(header::ACCEPT_RANGES, "bytes");
    if length == 0 {
        return base
            .header(header::CONTENT_LENGTH, 0)
            .body(Cow::Borrowed(&[][..]))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR);
    }
    let (start, end) = match range.as_deref() {
        None => (0, length - 1),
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
    let end = end.min(start.saturating_add(MOST_ANSWER) - 1);
    let body = super::media::read(media, start, end - start + 1)
        .await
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
    fn a_request_names_a_space_an_artifact_a_version_and_a_media_type() {
        let found = asked(&uri(
            "misty-media://localhost/sp_1/art_2/3?type=video%2Fmp4",
        ))
        .unwrap();
        assert_eq!(
            (
                found.space.as_str(),
                found.artifact.as_str(),
                found.version,
                found.mime.as_str()
            ),
            ("sp_1", "art_2", 3, "video/mp4")
        );
        assert!(asked(&uri(
            "http://misty-media.localhost/sp_1/art_2/3?type=audio%2Fmpeg"
        ))
        .is_some());
        assert!(asked(&uri(
            "misty-media://localhost/sp_1%2Fart_2%2F3?type=image%2Fpng"
        ))
        .is_some());
        for refused in [
            "misty-media://localhost/sp_1/art_2/0?type=video%2Fmp4",
            "misty-media://localhost/sp_1/art_2?type=video%2Fmp4",
            "misty-media://localhost/sp_1/art_2/3/x?type=video%2Fmp4",
            "misty-media://localhost/sp_1/..%2Fx/3?type=video%2Fmp4",
            "misty-media://localhost/sp_1/art_2/3?type=text%2Fhtml",
            "misty-media://localhost/sp_1/art_2/3?type=image%2Fsvg%2Bxml",
            "misty-media://localhost/sp_1/art_2/3",
        ] {
            assert!(asked(&uri(refused)).is_none(), "{refused}");
        }
    }
}

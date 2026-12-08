use std::io::Cursor;

use super::*;

const ORIGIN: &str = "misty://localhost";

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("misty-protocol-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

fn picture(width: u32, height: u32) -> Vec<u8> {
    let mut body = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        width,
        height,
        image::Rgb([200, 40, 90]),
    ))
    .write_to(&mut body, image::ImageFormat::Png)
    .unwrap();
    body.into_inner()
}

fn request(range: Option<&str>) -> Request<Vec<u8>> {
    let mut builder = Request::builder().uri("misty-disk://localhost/x");
    if let Some(range) = range {
        builder = builder.header(header::RANGE, range);
    }
    builder.body(Vec::new()).unwrap()
}

fn served(path: &Path, range: Option<&str>) -> Result<Served, StatusCode> {
    serve(&request(range), path.to_path_buf(), ORIGIN)
}

fn header_of(response: &Served, name: header::HeaderName) -> Option<&str> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
}

#[test]
fn a_small_file_is_served_whole_with_its_kind() {
    let (_dir, root) = scratch();
    let png = root.join("dot.png");
    let body = picture(4, 4);
    std::fs::write(&png, &body).unwrap();
    let response = served(&png, None).unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.body().as_ref(), body.as_slice());
    assert_eq!(
        header_of(&response, header::CONTENT_TYPE),
        Some("image/png")
    );
    assert_eq!(
        header_of(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some(ORIGIN)
    );
    assert_eq!(
        header_of(&response, header::CACHE_CONTROL),
        Some("no-store")
    );
    assert!(header_of(&response, header::CONTENT_SECURITY_POLICY).is_some());

    let pdf = root.join("book.pdf");
    std::fs::write(&pdf, b"%PDF-1.4").unwrap();
    let response = served(&pdf, None).unwrap();
    assert_eq!(
        header_of(&response, header::CONTENT_TYPE),
        Some("application/pdf")
    );
    assert!(header_of(&response, header::CONTENT_SECURITY_POLICY).is_none());
}

#[test]
fn pages_and_missing_files_are_not_served() {
    let (_dir, root) = scratch();
    let page = root.join("page.html");
    std::fs::write(&page, b"<script></script>").unwrap();
    assert_eq!(
        served(&page, None).unwrap_err(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        served(&root.join("gone.png"), None).unwrap_err(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(not_found(io::Error::other("no")), StatusCode::FORBIDDEN);
    let refused = status(StatusCode::FORBIDDEN, ORIGIN);
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert!(refused.body().is_empty());
}

#[test]
fn a_range_is_served_in_part_and_a_range_past_the_end_is_refused() {
    let (_dir, root) = scratch();
    let song = root.join("song.mp3");
    std::fs::write(&song, b"0123456789").unwrap();
    let response = served(&song, Some("bytes=2-5")).unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.body().as_ref(), b"2345");
    assert_eq!(
        header_of(&response, header::CONTENT_RANGE),
        Some("bytes 2-5/10")
    );
    let past = served(&song, Some("bytes=50-60")).unwrap();
    assert_eq!(past.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(header_of(&past, header::CONTENT_RANGE), Some("bytes */10"));
}

#[test]
fn large_media_is_served_in_parts_and_large_documents_not_at_all() {
    let (_dir, root) = scratch();
    let film = root.join("film.mp4");
    std::fs::File::create(&film)
        .unwrap()
        .set_len(WHOLE_ANY + 1)
        .unwrap();
    let response = served(&film, None).unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.body().len() as u64, RANGE_CHUNK * 8);

    let book = root.join("huge.pdf");
    std::fs::File::create(&book)
        .unwrap()
        .set_len(WHOLE_PICTURE + 1)
        .unwrap();
    assert_eq!(
        served(&book, None).unwrap_err(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

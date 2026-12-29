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

fn served(path: &Path, wanted: Wanted, range: Option<&str>) -> Result<Served, StatusCode> {
    serve(
        &request(range),
        Asked::Disk(path.to_path_buf()),
        wanted,
        ORIGIN,
        None,
    )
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
    let response = served(&png, Wanted::File, None).unwrap();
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
    let response = served(&pdf, Wanted::File, None).unwrap();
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
        served(&page, Wanted::File, None).unwrap_err(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        served(&root.join("gone.png"), Wanted::File, None).unwrap_err(),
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
    let response = served(&song, Wanted::File, Some("bytes=2-5")).unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.body().as_ref(), b"2345");
    assert_eq!(
        header_of(&response, header::CONTENT_RANGE),
        Some("bytes 2-5/10")
    );
    let past = served(&song, Wanted::File, Some("bytes=50-60")).unwrap();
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
    let response = served(&film, Wanted::File, None).unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.body().len() as u64, RANGE_CHUNK * 8);

    let book = root.join("huge.pdf");
    std::fs::File::create(&book)
        .unwrap()
        .set_len(WHOLE_PICTURE + 1)
        .unwrap();
    assert_eq!(
        served(&book, Wanted::File, None).unwrap_err(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

#[test]
fn a_small_picture_is_its_own_thumbnail() {
    let (_dir, root) = scratch();
    let png = root.join("small.png");
    let body = picture(20, 20);
    std::fs::write(&png, &body).unwrap();
    let response = served(&png, Wanted::Thumbnail(64), None).unwrap();
    assert_eq!(response.body().as_ref(), body.as_slice());
    assert_eq!(
        header_of(&response, header::CACHE_CONTROL),
        Some("private, max-age=31536000, immutable")
    );
}

#[test]
fn a_large_picture_is_made_small_and_kept_for_next_time() {
    let (_dir, root) = scratch();
    let png = root.join("large.png");
    std::fs::write(&png, picture(300, 200)).unwrap();
    let cache = ThumbnailCache::at(root.join("thumbnails"));
    let first = serve(
        &request(None),
        Asked::Disk(png.clone()),
        Wanted::Thumbnail(32),
        ORIGIN,
        Some(&cache),
    )
    .unwrap();
    let made = first.body().to_vec();
    assert!(picture_mime(&made).is_some());
    let decoded_size = image::load_from_memory(&made).unwrap();
    assert!(decoded_size.width() <= 32 && decoded_size.height() <= 32);
    let kept: Vec<_> = std::fs::read_dir(&cache.dir).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1);

    let again = serve(
        &request(None),
        Asked::Disk(png),
        Wanted::Thumbnail(32),
        ORIGIN,
        Some(&cache),
    )
    .unwrap();
    assert_eq!(again.body().as_ref(), made.as_slice());
}

#[test]
fn a_picture_is_shrunk_to_fit_and_keeps_its_transparency() {
    let opaque = decoded(&picture(100, 50), 20).unwrap();
    assert_eq!(opaque.1, "image/jpeg");
    let shown = image::load_from_memory(&opaque.0).unwrap();
    assert_eq!((shown.width(), shown.height()), (20, 10));

    let mut clear = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::new(8, 8))
        .write_to(&mut clear, image::ImageFormat::Png)
        .unwrap();
    let kept = decoded(&clear.into_inner(), 64).unwrap();
    assert_eq!(kept.1, "image/png");
    assert!(decoded(b"not a picture", 64).is_none());
}

#[test]
fn a_thumbnail_of_something_gone_is_not_found() {
    let (_dir, root) = scratch();
    assert_eq!(
        served(&root.join("gone.png"), Wanted::Thumbnail(64), None).unwrap_err(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        served(&root.join("gone.mov"), Wanted::Frame(64, 2), None).unwrap_err(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(extension(Path::new("/a/B.PNG")), "png");
    assert_eq!(extension(Path::new("/a/b")), "");
}

#[cfg(unix)]
#[test]
fn a_place_the_person_has_not_opened_is_refused() {
    let _turn = super::super::files_gate::turn();
    let outside = Path::new("/misty-outside-test/photo.png");
    for wanted in [Wanted::File, Wanted::Thumbnail(64), Wanted::Frame(64, 0)] {
        assert_eq!(
            served(outside, wanted, None).unwrap_err(),
            StatusCode::FORBIDDEN
        );
    }
}

#[cfg(unix)]
#[test]
fn a_file_of_another_place_is_served_through_its_provider() {
    let data = tempfile::Builder::new()
        .prefix("misty-protocol-data-")
        .tempdir()
        .unwrap()
        .keep();
    let sources = misty_core::sources::Sources::open(&data).unwrap();
    let (_dir, root) = scratch();
    std::fs::write(root.join("clip.mp3"), b"0123456789").unwrap();
    let place = sources
        .add(
            misty_core::sources::SourceKind::Folder,
            "Protocol place",
            misty_core::sources::Origin::Local {
                path: root.clone(),
                volume: None,
            },
            false,
        )
        .unwrap();
    let response = serve(
        &request(Some("bytes=1-3")),
        Asked::Place {
            source: place.id.0.clone(),
            path: "clip.mp3".into(),
        },
        Wanted::File,
        ORIGIN,
        None,
    )
    .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.body().as_ref(), b"123");
    std::fs::create_dir_all(root.join("folder")).unwrap();
    assert_eq!(
        serve(
            &request(None),
            Asked::Place {
                source: place.id.0.clone(),
                path: "folder".into(),
            },
            Wanted::File,
            ORIGIN,
            None,
        )
        .unwrap_err(),
        StatusCode::NOT_FOUND
    );
}

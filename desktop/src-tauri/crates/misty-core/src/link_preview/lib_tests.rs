use super::*;

#[test]
fn a_site_is_named_by_its_host_without_www() {
    assert_eq!(
        host_label(&url::Url::parse("https://www.example.com/a").unwrap()),
        "example.com"
    );
    assert_eq!(
        host_label(&url::Url::parse("https://docs.example.com").unwrap()),
        "docs.example.com"
    );
}

#[test]
fn only_pages_json_and_pictures_are_fetched_as_such() {
    assert!(html(""));
    assert!(html("text/html; charset=utf-8"));
    assert!(html("application/xhtml+xml"));
    assert!(!html("application/pdf"));
    assert!(json("application/json"));
    assert!(json("text/json"));
    assert!(!json("text/html"));
    for kind in ["image/jpeg", "image/png", "image/webp", "image/gif; x=1"] {
        assert!(image_type(kind));
    }
    assert!(!image_type("image/svg+xml"));
}

#[test]
fn a_picture_is_shrunk_to_a_small_jpeg() {
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::new(1000, 500))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let jpeg = shrink(&png).unwrap();
    let small = image::load_from_memory(&jpeg).unwrap();
    assert_eq!(
        (small.width(), small.height()),
        (THUMBNAIL_EDGE, THUMBNAIL_EDGE / 2)
    );
    assert!(shrink(b"not a picture").is_none());
}

#[test]
fn bytes_become_a_data_address() {
    assert_eq!(data_url("image/png", b"hi"), "data:image/png;base64,aGk=");
}

#[tokio::test]
async fn only_web_addresses_are_previewed() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    assert!(preview("not a url").await.is_none());
    assert!(preview("file:///etc/hosts").await.is_none());
    assert!(preview("http://127.0.0.1:9/").await.is_none());
}

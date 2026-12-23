use super::*;

fn response(status: u16, body: &[u8], truncated: bool) -> RawResponse {
    RawResponse {
        final_url: url::Url::parse("https://example.com/favicon.ico").unwrap(),
        status,
        content_type: "image/png".into(),
        body: body.to_vec(),
        truncated,
    }
}

#[test]
fn only_a_whole_successful_image_becomes_a_data_address() {
    assert_eq!(
        encoded(&response(200, b"GIF89a", false)).as_deref(),
        Some("data:image/gif;base64,R0lGODlh")
    );
    assert_eq!(
        encoded(&response(200, b"BMxx", false)).as_deref(),
        Some("data:image/bmp;base64,Qk14eA==")
    );
    assert_eq!(encoded(&response(404, b"GIF89a", false)), None);
    assert_eq!(encoded(&response(200, b"GIF89a", true)), None);
    assert_eq!(encoded(&response(200, b"", false)), None);
    assert_eq!(encoded(&response(200, b"<html>", false)), None);
}

#[test]
fn pages_are_told_apart_from_pictures() {
    assert!(is_page("text/html; charset=utf-8"));
    assert!(is_page("application/xhtml+xml"));
    assert!(!is_page("image/png"));
    assert!(may_be_icon_or_page("text/html"));
    assert!(may_be_icon_or_page("image/svg+xml"));
    assert!(may_be_icon_or_page("text/plain"));
    assert!(!may_be_icon_or_page("application/json"));
    assert_eq!(image_kind(b"\xef\xbb\xbf<svg/>"), Some("image/svg+xml"));
    assert_eq!(image_kind(b"RIFF\0\0\0\0WAVE"), None);
}

#[test]
fn an_inline_icon_is_kept_only_when_it_is_a_small_picture() {
    let small = url::Url::parse("data:image/png;base64,iVBORw0KGgo=").unwrap();
    assert_eq!(inline_icon(&small).as_deref(), Some(small.as_str()));
    let text = url::Url::parse("data:text/plain,hello").unwrap();
    assert_eq!(inline_icon(&text), None);
    let big = url::Url::parse(&format!(
        "data:image/png;base64,{}",
        "A".repeat(ICON_BYTES * 4 / 3)
    ))
    .unwrap();
    assert_eq!(inline_icon(&big), None);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    assert_eq!(
        runtime.block_on(icon_at(&small)).as_deref(),
        Some(small.as_str())
    );
    assert_eq!(runtime.block_on(icon_at(&text)), None);
}

#[test]
fn links_without_a_usable_address_or_kind_are_skipped() {
    let base = url::Url::parse("https://example.com/").unwrap();
    let page = br#"<link rel="icon"><link href="/no-rel.png"><link rel="icon" href="javascript:alert(1)"><link rel="icon" href="data:image/png;base64,AA=="><link rel="icon" href="http://[bad"><link rel="apple-touch-icon-precomposed" href="/p.png">"#;
    let found: Vec<String> = declared_icons(page, &base)
        .into_iter()
        .map(|url| url.to_string())
        .collect();
    assert_eq!(
        found,
        vec!["data:image/png;base64,AA==", "https://example.com/p.png"]
    );
    assert!(declared_icons(b"<html></html>", &base).is_empty());
}

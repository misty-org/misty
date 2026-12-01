use super::*;

#[test]
fn readable_pages_are_text_markup_json_or_pdf() {
    for kind in [
        "",
        "text/plain",
        "application/xhtml+xml",
        "application/xml",
        "application/json",
        "application/pdf",
    ] {
        assert!(readable_type(kind), "{kind}");
    }
    assert!(!readable_type("image/png"));
    assert!(!readable_type("application/zip"));
}

#[test]
fn pictures_are_the_four_web_kinds() {
    assert!(picture_type("image/png"));
    assert!(picture_type("image/jpeg; charset=binary"));
    assert!(picture_type(" image/webp "));
    assert!(picture_type("image/gif"));
    assert!(!picture_type("image/svg+xml"));
    assert!(!picture_type(""));
}

#[test]
fn a_saved_path_is_decoded_whole() {
    assert_eq!(
        percent_decode_path("/Users/a/My%20Notes/caf%C3%A9.md"),
        "/Users/a/My Notes/café.md"
    );
    assert_eq!(percent_decode_path("50%zz"), "50%zz");
}

#[test]
fn a_dropped_name_loses_control_characters_and_is_kept_short() {
    assert_eq!(percent_decode("a%0Ab%09c"), "abc");
    assert_eq!(percent_decode(&"x".repeat(300)).chars().count(), 200);
}

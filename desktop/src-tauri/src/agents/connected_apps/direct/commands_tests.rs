use super::*;

#[test]
fn only_a_profile_window_connects_apps() {
    let refused = person_of("settings").unwrap_err();
    assert_eq!(refused.code, "not_allowed");
    assert!(refused.message.contains("connect apps"));
    assert_eq!(
        person_of("window-5151").unwrap(),
        super::super::super::SIGNED_OUT
    );
    crate::agents::run_control::windows::note_window("window-5152", "acct-5");
    assert_eq!(person_of("window-5152").unwrap(), "acct-5");
}

#[test]
fn a_connection_needs_a_secure_address_and_a_name() {
    let (name, done) = connect_request(
        "https://mcp.maker.example",
        "  Maker  ",
        Some("https://misty.example/done"),
    )
    .unwrap();
    assert_eq!(name, "Maker");
    assert_eq!(done.as_deref(), Some("https://misty.example/done"));
    let long = "x".repeat(80);
    let (name, done) = connect_request("https://mcp.maker.example", &long, None).unwrap();
    assert_eq!(name.chars().count(), 60);
    assert!(done.is_none());
    let (_, done) = connect_request(
        "https://mcp.maker.example",
        "Maker",
        Some("https://misty.example/done?token=1"),
    )
    .unwrap();
    assert!(done.is_none());
    assert_eq!(
        connect_request("http://mcp.maker.example", "Maker", None)
            .unwrap_err()
            .code,
        "invalid_request"
    );
    assert_eq!(
        connect_request("https://mcp.maker.example", "   ", None)
            .unwrap_err()
            .message,
        "That app can't be connected."
    );
}

#[test]
fn an_address_with_no_usable_host_is_still_an_app() {
    assert_eq!(app_key("not a url"), "app");
    assert_eq!(app_key("https://localhost/mcp"), "localhost");
    assert_eq!(app_key("https://Mcp.Ex-Ample.COM/mcp"), "example");
    assert_eq!(app_key("https://mcp.io.com/x"), "io");
    assert_eq!(app_key("https://mcp.notion.com/mcp"), "notion");
    assert_eq!(app_key("https://mcp.example.co.uk/mcp"), "example");
}

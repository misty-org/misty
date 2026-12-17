// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong): terminal.rs and the
// output batching of event_sink.rs. See NOTICE.

use super::*;

#[test]
fn text_split_across_reads_is_kept_whole() {
    let mut stream = Utf8Stream::default();
    let text = "héllo 中文";
    let bytes = text.as_bytes();
    let cut = text.find('中').unwrap() + 1;
    let first = stream.feed(&bytes[..cut]);
    let second = stream.feed(&bytes[cut..]);
    assert_eq!(first, "héllo ");
    assert_eq!(format!("{first}{second}"), text);
}

#[test]
fn bytes_that_are_not_text_are_dropped_and_reading_goes_on() {
    let mut stream = Utf8Stream::default();
    assert_eq!(stream.feed(b"ok\xff\xfeend"), "okend");
    assert_eq!(stream.feed(b"\xe4"), "");
    assert_eq!(stream.feed("\u{4e2d}".as_bytes()[1..].as_ref()), "中");
}

#[test]
fn output_waits_for_the_interval_unless_it_is_large() {
    let mut pending = Pending::default();
    assert_eq!(pending.push(None, "\"a\"".into()), Next::Schedule);
    assert_eq!(pending.push(None, "\"b\"".into()), Next::Wait);
    assert_eq!(pending.take("window").as_deref(), Some("[\"a\",\"b\"]"));
    assert_eq!(pending.take("window"), None);
    assert_eq!(pending.push(None, "\"c\"".into()), Next::Schedule);
    let big = format!("\"{}\"", "x".repeat(FLUSH_BYTES));
    assert_eq!(pending.push(None, big), Next::Flush);
    assert!(pending.take("window").unwrap().starts_with("[\"c\","));
    assert_eq!(pending.bytes, 0);
}

#[test]
fn the_locale_is_always_utf8() {
    assert_eq!(utf8_locale("de_DE.UTF-8"), "de_DE.UTF-8");
    assert_eq!(utf8_locale("C"), "en_US.UTF-8");
    assert_eq!(utf8_locale(""), "en_US.UTF-8");
}

fn tracking(expected: u64) -> HashMap<String, Tracked> {
    HashMap::from([(
        "t".to_owned(),
        Tracked {
            window: "window-1".into(),
            account: "test".into(),
            folder: PathBuf::from("project"),
            mode: None,
            expected,
            text: Utf8Stream::default(),
            catching_up: false,
            tui_detached: false,
        },
    )])
}

#[test]
fn a_host_that_is_gone_closes_every_terminal_it_kept() {
    let mut held = tracking(4);
    assert_eq!(
        left(&mut held),
        vec![("t".to_owned(), "window-1".to_owned())]
    );
    assert!(held.is_empty());
    assert!(matches!(
        deliver(&mut held, "t", 4, b"late"),
        Delivered::Nothing
    ));
}

#[test]
fn a_detached_tui_does_not_render_output_or_request_recovery() {
    let mut held = tracking(4);
    held.get_mut("t").unwrap().tui_detached = true;
    assert!(matches!(
        deliver(&mut held, "t", 4, b"while away"),
        Delivered::Nothing
    ));
    assert!(matches!(
        deliver(&mut held, "t", 90, b"new frame"),
        Delivered::Nothing
    ));
    assert_eq!(held["t"].expected, 4);
    assert!(!held["t"].catching_up);
}

#[test]
fn output_already_shown_is_skipped_and_a_gap_asks_to_catch_up_once() {
    let mut held = tracking(0);
    assert!(matches!(
        deliver(&mut held, "t", 0, b"hello"),
        Delivered::Shown(window, text) if window == "window-1" && text == "hello"
    ));
    assert!(matches!(
        deliver(&mut held, "t", 3, b"lo world"),
        Delivered::Shown(_, text) if text == " world"
    ));
    assert!(matches!(
        deliver(&mut held, "t", 0, b"hel"),
        Delivered::Nothing
    ));
    assert!(matches!(
        deliver(&mut held, "t", 20, b"x"),
        Delivered::Behind(11)
    ));
    assert!(matches!(
        deliver(&mut held, "t", 21, b"y"),
        Delivered::Nothing
    ));
    assert!(matches!(
        deliver(&mut held, "other", 0, b"z"),
        Delivered::Nothing
    ));
}

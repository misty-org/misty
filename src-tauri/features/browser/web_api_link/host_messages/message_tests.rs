use super::*;

#[test]
fn drag_and_zoom_messages_carry_a_token_and_a_switch() {
    let drag = drag_message(r#"{"token":"t","drag":true}"#).unwrap();
    assert_eq!(drag.token, "t");
    assert!(drag.drag);
    assert!(!zoom_message(r#"{"token":"t","zoom":false}"#).unwrap().zoom);
    for raw in [
        r#"{"token":"t","drag":"yes"}"#,
        r#"{"token":"t","drag":true,"extra":1}"#,
        r#"{"drag":true}"#,
    ] {
        assert!(drag_message(raw).is_none(), "{raw}");
    }
    assert!(zoom_message(r#"{"token":"t"}"#).is_none());
    let long = format!(r#"{{"token":"{}","drag":true}}"#, "x".repeat(1100));
    assert!(drag_message(&long).is_none());
    let long = format!(r#"{{"token":"{}","zoom":true}}"#, "x".repeat(1100));
    assert!(zoom_message(&long).is_none());
}

#[test]
fn caret_messages_take_a_bounded_rect_or_none() {
    let message = caret_message(r#"{"token":"t","caret":{"x":1,"y":-2,"w":0,"h":18}}"#).unwrap();
    let rect = message.caret.unwrap();
    assert_eq!((rect.x, rect.y, rect.w, rect.h), (1.0, -2.0, 0.0, 18.0));
    assert!(caret_message(r#"{"token":"t","caret":null}"#)
        .unwrap()
        .caret
        .is_none());
    for raw in [
        r#"{"token":"t","caret":{"x":1,"y":2,"w":-1,"h":18}}"#,
        r#"{"token":"t","caret":{"x":1,"y":2,"w":1,"h":-0.5}}"#,
        r#"{"token":"t","caret":{"x":2000000,"y":2,"w":1,"h":1}}"#,
        r#"{"token":"t","caret":{"x":1,"y":2,"w":1}}"#,
        r#"{"token":"t","place":{"x":1}}"#,
    ] {
        assert!(caret_message(raw).is_none(), "{raw}");
    }
    let long = format!(r#"{{"token":"{}","caret":null}}"#, "x".repeat(600));
    assert!(caret_message(&long).is_none());
}

#[test]
fn fullscreen_messages_name_the_change_and_stay_small() {
    let message = fullscreen_message(r#"{"token":"t","fullscreen":true}"#).unwrap();
    assert_eq!(message.token, "t");
    assert!(message.fullscreen);
    assert!(fullscreen_message(r#"{"token":"t","full":true}"#).is_none());
    assert!(fullscreen_message(r#"{"token":"t","fullscreen":1}"#).is_none());
    let long = format!(r#"{{"token":"{}","fullscreen":true}}"#, "x".repeat(300));
    assert!(fullscreen_message(&long).is_none());
}

#[test]
fn a_background_may_be_bare_and_oversized_messages_are_dropped() {
    let message =
        background_message(r##"{"token":"t","background":"#AbCdEf","bare":true}"##).unwrap();
    assert!(message.bare);
    assert_eq!(message.background, "#AbCdEf");
    assert!(
        !background_message(r##"{"token":"t","background":"#000000"}"##)
            .unwrap()
            .bare
    );
    let long = format!(
        r##"{{"token":"{}","background":"#000000"}}"##,
        "x".repeat(1100)
    );
    assert!(background_message(&long).is_none());
    let long = format!(r#"{{"token":"{}","status":"loaded"}}"#, "x".repeat(1100));
    assert!(status_message(&long).is_none());
    let status =
        status_message(r#"{"token":"t","status":"location","url":"https://a.example/"}"#).unwrap();
    assert!(matches!(status.status, StatusChange::Location));
    assert_eq!(status.url.as_deref(), Some("https://a.example/"));
    let long = format!(r#"{{"navigate":"misty-shortcut:{}"}}"#, "x".repeat(400_001));
    assert!(navigate_message(&long).is_none());
    let long = format!(
        r#"{{"token":"{}","pointer":{{"x":1,"y":1,"inside":true}}}}"#,
        "x".repeat(1100)
    );
    assert!(pointer_message(&long).is_none());
}

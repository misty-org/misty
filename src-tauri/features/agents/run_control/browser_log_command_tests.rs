use base64::Engine;

use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;

fn entry(run: &str, picture: Option<String>) -> LogEntryIn {
    LogEntryIn {
        run_id: run.into(),
        call_id: "toolu_a".into(),
        operation: "browser.click".into(),
        url: "https://example.com/".into(),
        state: "completed".into(),
        picture,
        ..LogEntryIn::default()
    }
}

fn jpeg(bytes: &[u8]) -> String {
    format!(
        "{JPEG}{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

#[tokio::test]
async fn only_a_profile_window_uses_the_browser_log() {
    let fixture = Fixture::new();
    let main = fixture.window("settings", "");
    let refused = "Only a profile's window can use a run's browser log.";
    assert_eq!(
        agent_browser_log_record(fixture.handle(), main.clone(), entry("r", None))
            .await
            .unwrap_err(),
        refused
    );
    assert_eq!(
        agent_browser_log(fixture.handle(), main.clone(), "r".into())
            .await
            .unwrap_err(),
        refused
    );
    assert_eq!(
        agent_browser_log_picture(fixture.handle(), main, "r".into(), "a.jpg".into())
            .await
            .unwrap_err(),
        refused
    );
}

#[tokio::test]
async fn a_logged_action_keeps_its_picture_for_its_own_account() {
    let fixture = Fixture::new();
    fixture.start("log-root", "me", "");
    fixture.start("log-child", "me", "log-root");
    let mine = fixture.window("window-7401", "me");
    let theirs = fixture.window("window-7402", "them");
    agent_browser_log_record(
        fixture.handle(),
        mine.clone(),
        entry("log-child", Some(jpeg(b"\xff\xd8one"))),
    )
    .await
    .unwrap();
    agent_browser_log_record(fixture.handle(), theirs.clone(), entry("log-child", None))
        .await
        .unwrap();
    let log = agent_browser_log(fixture.handle(), mine.clone(), "log-child".into())
        .await
        .unwrap();
    assert_eq!(log.len(), 1);
    assert!(log[0].nested);
    let picture = log[0].picture.clone();
    assert!(picture.ends_with(".jpg"));
    assert!(fixture.pictures().join("log-root").join(&picture).exists());
    assert!(
        agent_browser_log(fixture.handle(), theirs.clone(), "log-root".into())
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        agent_browser_log_picture(
            fixture.handle(),
            mine.clone(),
            "log-root".into(),
            picture.clone()
        )
        .await
        .unwrap(),
        jpeg(b"\xff\xd8one")
    );
    assert_eq!(
        agent_browser_log_picture(fixture.handle(), theirs, "log-root".into(), picture)
            .await
            .unwrap_err(),
        "That picture is gone."
    );
    assert_eq!(
        agent_browser_log_picture(fixture.handle(), mine, "log-root".into(), "../x.jpg".into())
            .await
            .unwrap_err(),
        "That isn't a browser log picture."
    );
}

#[tokio::test]
async fn a_picture_that_is_not_a_small_jpeg_is_dropped() {
    let fixture = Fixture::new();
    fixture.start("log-drop", "me", "");
    let mine = fixture.window("window-7403", "me");
    for picture in [
        "data:image/png;base64,AAAA".to_owned(),
        format!("{JPEG}not base64!"),
        jpeg(&vec![0u8; MAX_PICTURE_BYTES + 1]),
    ] {
        agent_browser_log_record(
            fixture.handle(),
            mine.clone(),
            entry("log-drop", Some(picture)),
        )
        .await
        .unwrap();
    }
    let log = agent_browser_log(fixture.handle(), mine, "log-drop".into())
        .await
        .unwrap();
    assert_eq!(log.len(), 3);
    assert!(log.iter().all(|row| row.picture.is_empty()));
    assert!(!fixture.pictures().join("log-drop").exists());
}

#[tokio::test]
async fn before_misty_starts_the_log_is_quiet() {
    let fixture = Fixture::bare();
    let window = fixture.window("window-7404", "me");
    agent_browser_log_record(fixture.handle(), window.clone(), entry("r", None))
        .await
        .unwrap();
    assert!(
        agent_browser_log(fixture.handle(), window.clone(), "r".into())
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        agent_browser_log_picture(fixture.handle(), window, "r".into(), "abc.jpg".into())
            .await
            .unwrap_err(),
        "Misty is still starting."
    );
}

use tauri::ipc::{InvokeResponseBody, IpcResponse};

use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;

#[test]
fn only_recordings_and_videos_are_transcribed() {
    let kind = |name: &str| media_type(std::path::Path::new(name));
    assert_eq!(kind("talk.MP3"), Some("audio/mpeg"));
    assert_eq!(kind("a.oga"), Some("audio/ogg"));
    assert_eq!(kind("clip.mov"), Some("video/quicktime"));
    assert_eq!(kind("notes.txt"), None);
    assert_eq!(kind("no-extension"), None);
}

#[test]
fn an_overview_lives_under_misty_s_own_folder_by_a_plain_id() {
    let fixture = Fixture::new();
    let app = fixture.handle();
    let path = overview_path(&app, "lesson-1").unwrap();
    assert!(path.ends_with("tutor/overviews/lesson-1.wav"));
    for bad in ["", "../escape", "a/b", "dot.dot", &"x".repeat(101)] {
        assert_eq!(
            overview_path(&app, bad).unwrap_err(),
            "That overview can't be found.",
            "{bad}"
        );
    }
}

#[tokio::test]
async fn an_overview_is_played_and_deleted_only_from_a_profile_window() {
    let fixture = Fixture::new();
    let app = fixture.handle();
    let main = fixture.window("settings", "");
    assert_eq!(
        tutor_overview_audio(app.clone(), main.clone(), "o1".into())
            .await
            .err()
            .unwrap(),
        "Only Misty's own windows can play overviews."
    );
    assert_eq!(
        tutor_overview_delete(app.clone(), main, "o1".into())
            .await
            .unwrap_err(),
        "Only Misty's own windows can delete overviews."
    );
    let window = fixture.window("window-7701", "me");
    assert_eq!(
        tutor_overview_audio(app.clone(), window.clone(), "o1".into())
            .await
            .err()
            .unwrap(),
        "This overview's audio is gone. Make it again."
    );
    let path = overview_path(&app, "o1").unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"RIFFwave").unwrap();
    let response = tutor_overview_audio(app.clone(), window.clone(), "o1".into())
        .await
        .unwrap();
    match response.body().unwrap() {
        InvokeResponseBody::Raw(bytes) => assert_eq!(bytes, b"RIFFwave"),
        InvokeResponseBody::Json(_) => panic!("expected the audio's bytes"),
    }
    tutor_overview_delete(app.clone(), window.clone(), "o1".into())
        .await
        .unwrap();
    assert!(!path.exists());
    tutor_overview_delete(app, window, "o1".into())
        .await
        .unwrap();
}

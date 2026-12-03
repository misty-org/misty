use tauri::test::MockRuntime;

use super::*;

fn webviews() -> (
    tauri::App<MockRuntime>,
    tauri::Webview<MockRuntime>,
    tauri::Webview<MockRuntime>,
) {
    let app = tauri::test::mock_app();
    for label in ["window-3", "settings"] {
        tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
            .build()
            .unwrap();
    }
    let person = tauri::Manager::get_webview(&app, "window-3").unwrap();
    let other = tauri::Manager::get_webview(&app, "settings").unwrap();
    (app, person, other)
}

#[test]
fn only_the_three_drives_have_a_sign_in() {
    let clients = CloudClients::default();
    for service in ["gdrive", "onedrive", "dropbox"] {
        assert!(vendor(service, &clients).is_some());
        assert!(vendor_of(service, &clients).is_some());
    }
    assert!(vendor("s3", &clients).is_none());
    assert_eq!(vendor("dropbox", &clients).unwrap().port, 53682);
    assert_eq!(vendor("gdrive", &clients).unwrap().port, 0);
}

#[test]
fn the_challenge_is_the_verifier_s_hash() {
    assert_eq!(
        challenge_of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let first = random_text();
    assert_eq!(first.len(), 43);
    assert_ne!(first, random_text());
    assert!(now_s() > 1_700_000_000);
}

#[test]
fn the_callback_hands_back_its_code_only_for_this_request() {
    let asked = |target: &str| format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert_eq!(
        callback_code(&asked("/callback?code=abc&state=s1"), "s1"),
        Some(Ok("abc".into()))
    );
    assert_eq!(
        callback_code(&asked("/callback?code=abc&state=other"), "s1"),
        Some(Err("The sign-in came back for another request.".into()))
    );
    assert_eq!(
        callback_code(&asked("/callback?error=access_denied&state=s1"), "s1"),
        Some(Err("The sign-in was cancelled.".into()))
    );
    assert_eq!(callback_code(&asked("/favicon.ico"), "s1"), None);
    assert_eq!(callback_code("", "s1"), None);
}

#[test]
fn a_fresh_token_is_kept_and_a_stale_one_needs_what_it_lacks() {
    let id = SourceId("src_oauth_test".into());
    let mut fresh = BTreeMap::from([
        ("expires_at".to_owned(), (now_s() + 3600).to_string()),
        ("service".to_owned(), "gdrive".to_owned()),
    ]);
    assert!(keep_fresh(&id, &mut fresh).is_ok());

    let mut unknown = BTreeMap::from([("service".to_owned(), "s3".to_owned())]);
    assert_eq!(
        keep_fresh(&id, &mut unknown).unwrap_err(),
        "That storage's sign-in isn't known."
    );

    for service in ["gdrive", "onedrive", "dropbox"] {
        let mut stale = BTreeMap::from([("service".to_owned(), service.to_owned())]);
        assert_eq!(
            keep_fresh(&id, &mut stale).unwrap_err(),
            "Sign in to that storage again."
        );
    }
}

#[tokio::test]
async fn only_a_profile_window_signs_in_to_a_known_drive() {
    let (_app, person, other) = webviews();
    let request = |service: &str| SignInRequest {
        service: service.into(),
        name: "Drive".into(),
        root: String::new(),
        contents: false,
    };
    assert_eq!(
        sources_cloud_sign_in(person, request("s3"))
            .await
            .unwrap_err(),
        "Misty doesn't sign in to that storage."
    );
    assert!(sources_cloud_sign_in(other, request("gdrive"))
        .await
        .is_err());
}

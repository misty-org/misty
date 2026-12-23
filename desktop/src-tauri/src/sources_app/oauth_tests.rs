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
    let clients = ClientIds::default();
    for service in ["gdrive", "onedrive", "dropbox"] {
        assert!(vendor(service, &clients).is_some());
        assert!(is_known(service));
    }
    assert!(vendor("s3", &clients).is_none() && !is_known("s3"));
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
        None,
        "any page can send this computer a request, and the real answer may still come"
    );
    assert_eq!(
        callback_code(&asked("/callback?error=access_denied&state=s1"), "s1"),
        Some(Err("The sign-in was cancelled.".into()))
    );
    assert_eq!(callback_code(&asked("/favicon.ico"), "s1"), None);
    assert_eq!(callback_code("", "s1"), None);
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

#[test]
fn a_fresh_token_is_kept_and_a_stale_one_needs_what_it_lacks() {
    let of = |pairs: &[(&str, String)]| -> Secrets {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    };
    let drive = ("service", "gdrive".to_owned());
    let until = |seconds: i64| ("expires_at", (now_s() + seconds).to_string());
    assert!(is_fresh(&of(&[drive.clone(), until(3600)])));
    assert!(!is_fresh(&of(&[drive.clone(), until(30)])));
    assert!(!is_fresh(&of(std::slice::from_ref(&drive))));
    assert!(is_fresh(&of(&[("password", "p".to_owned())])));
    let signed = of(&[
        drive.clone(),
        until(3600),
        ("access_token", "old".to_owned()),
    ]);
    assert!(is_usable(&signed, None) && is_usable(&signed, Some("older")));
    assert!(!is_usable(&signed, Some("old")));
    assert_eq!(
        refresh(&mut of(&[drive])).unwrap_err(),
        "Sign in to that storage again."
    );
}

#[test]
fn the_page_asked_for_is_the_vendor_s_own_with_pkce_state_and_this_computer_s_redirect() {
    let clients = ClientIds {
        gdrive_client_id: "g".into(),
        onedrive_client_id: "o".into(),
        dropbox_client_id: "d".into(),
    };
    for (service, host, redirect) in [
        (
            "gdrive",
            "accounts.google.com",
            "http://127.0.0.1:4000/callback",
        ),
        (
            "onedrive",
            "login.microsoftonline.com",
            "http://localhost:4000/callback",
        ),
        (
            "dropbox",
            "www.dropbox.com",
            "http://127.0.0.1:4000/callback",
        ),
    ] {
        let sign_in = SignIn::new(vendor(service, &clients).unwrap(), 4000);
        let page = url::Url::parse(&sign_in.page().unwrap()).unwrap();
        assert_eq!((page.scheme(), page.host_str()), ("https", Some(host)));
        let asked: BTreeMap<String, String> = page.query_pairs().into_owned().collect();
        assert_eq!(asked["redirect_uri"], redirect);
        assert_eq!(asked["state"], sign_in.state);
        assert_eq!(asked["code_challenge"], challenge_of(&sign_in.verifier));
        assert_eq!(asked["code_challenge_method"], "S256");
        assert!(!page.as_str().contains(&sign_in.verifier));
    }
    assert!(ready_vendor("gdrive", &ClientIds::default()).is_err());
}

#[test]
fn what_the_page_is_shown_never_holds_the_secret() {
    let mut ids = ClientIds {
        onedrive_client_id: "stays".into(),
        dropbox_client_id: "goes".into(),
        ..ClientIds::default()
    };
    let change: ClientsChange = serde_json::from_value(serde_json::json!({
        "gdriveClientId": " g ", "gdriveClientSecret": "hush", "dropboxClientId": ""
    }))
    .unwrap();
    ids.change(&change);
    let shown = serde_json::to_value(CloudClients {
        ids,
        gdrive_secret_saved: true,
    })
    .unwrap();
    assert_eq!(
        shown,
        serde_json::json!({
            "gdriveClientId": "g",
            "gdriveSecretSaved": true,
            "onedriveClientId": "stays",
            "dropboxClientId": "",
        })
    );
}

#[test]
fn a_refusal_is_told_without_the_answer_it_came_in() {
    let refused = |error: &str| {
        let answer = serde_json::json!({ "error": error, "access_token": "leaked" });
        tokens_of(false, &answer).unwrap_err()
    };
    assert_eq!(
        refused("invalid_grant"),
        "That sign-in ended. Sign in again."
    );
    assert!(!refused("anything").contains("leaked"));
    let answer = serde_json::json!({ "access_token": "a", "refresh_token": "r", "expires_in": 60 });
    let tokens = tokens_of(true, &answer).unwrap();
    assert_eq!(
        (
            tokens["access_token"].as_str(),
            tokens["refresh_token"].as_str()
        ),
        ("a", "r")
    );
}

#[tokio::test]
async fn an_answer_for_another_sign_in_is_passed_over() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let answer = tokio::spawn(async move { first_answer(&listener, "s1").await });
    let ask = |target: &'static str| async move {
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let request = format!("GET {target} HTTP/1.1\r\nHost: x\r\n\r\n");
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).await.unwrap();
        reply
    };
    assert!(ask("/callback?code=evil&state=s2").await.contains("404"));
    assert!(ask("/callback?code=good&state=s1").await.contains("200"));
    assert_eq!(answer.await.unwrap().unwrap(), "good");
}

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

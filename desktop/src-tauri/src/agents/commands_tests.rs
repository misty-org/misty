use tauri::test::MockRuntime;
use tauri::Manager;

use super::*;
use crate::agents::ListScopedFilesRequest;

struct Fixture {
    _directory: tempfile::TempDir,
    app: tauri::App<MockRuntime>,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        app.manage(MistyRuntime::new_with_data_root(Some(
            directory.path().to_path_buf(),
        )));
        Self {
            _directory: directory,
            app,
        }
    }

    fn webview(&self, label: &str) -> tauri::Webview<MockRuntime> {
        let window =
            tauri::WebviewWindowBuilder::new(&self.app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        let webview: &tauri::Webview<MockRuntime> = window.as_ref();
        webview.clone()
    }
}

fn listing(scope: &str) -> ListScopedFilesRequest {
    serde_json::from_value(serde_json::json!({ "scopeId": scope })).unwrap()
}

fn document(scope: &str) -> PrepareScopedAgentDocumentRequest {
    serde_json::from_value(serde_json::json!({ "scopeId": scope, "relativePath": "a.txt" }))
        .unwrap()
}

#[tokio::test]
async fn only_a_profile_window_reads_shared_folders() {
    let fixture = Fixture::new();
    let main = fixture.webview("settings");
    let state = fixture.app.state::<MistyRuntime>();
    let refused = agents_list_scoped_files(main.clone(), listing("s"), state.clone())
        .await
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "Only the Host can process approved device scopes."
    );
    let refused = agents_prepare_scoped_document(main, document("s"), state)
        .await
        .err()
        .unwrap();
    assert_eq!(
        refused.to_string(),
        "Only the Host can process approved device scopes."
    );
}

#[tokio::test]
async fn a_folder_never_shared_cannot_be_read() {
    let fixture = Fixture::new();
    let window = fixture.webview("window-1");
    let state = fixture.app.state::<MistyRuntime>();
    assert!(
        agents_list_scoped_files(window.clone(), listing("never-shared"), state.clone())
            .await
            .is_err()
    );
    assert!(
        agents_prepare_scoped_document(window, document("never-shared"), state.clone())
            .await
            .is_err()
    );
    assert!(agents_device_snapshot(state).await.unwrap().is_object());
}

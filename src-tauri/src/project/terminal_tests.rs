use tauri::{test::MockRuntime, Manager};

use super::*;
use crate::app::runtime::MistyRuntime;

const ACCOUNT: &str = "acct-terminal";

struct Fixture {
    app: tauri::App<MockRuntime>,
    _data: tempfile::TempDir,
    folder: std::path::PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        app.manage(MistyRuntime::new_with_data_root(Some(
            data.path().to_path_buf(),
        )));
        for label in ["window-31", "window-32", "settings"] {
            tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        }
        let folder = data.path().join("project");
        std::fs::create_dir_all(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let store = app.state::<MistyRuntime>().environment.store();
        crate::engines::store::add_project(&store, ACCOUNT, &folder.to_string_lossy()).unwrap();
        Self {
            app,
            _data: data,
            folder,
        }
    }

    fn webview(&self, label: &str) -> tauri::Webview<MockRuntime> {
        self.app.get_webview(label).unwrap()
    }
}

#[tokio::test]
async fn a_terminal_opens_only_in_a_linked_folder_of_a_profile_window() {
    let fixture = Fixture::new();
    let open_in = |label: &str, id: &str, folder: String| {
        project_terminal_open(
            fixture.app.handle().clone(),
            fixture.webview(label),
            ACCOUNT.into(),
            id.into(),
            folder,
            80,
            24,
            None,
        )
    };
    let folder = fixture.folder.to_string_lossy().into_owned();
    assert_eq!(
        open_in("settings", "t-1", folder.clone())
            .await
            .unwrap_err(),
        "Only a profile's window can do this."
    );
    assert_eq!(
        open_in("window-31", "", folder.clone()).await.unwrap_err(),
        "That isn't a terminal."
    );
    assert_eq!(
        open_in("window-31", &"x".repeat(129), folder.clone())
            .await
            .unwrap_err(),
        "That isn't a terminal."
    );
    assert_eq!(
        open_in("window-31", "t-1", "/elsewhere".into())
            .await
            .unwrap_err(),
        "That path isn't in a linked folder."
    );
    let file = fixture.folder.join("note.txt");
    std::fs::write(&file, b"x").unwrap();
    assert_eq!(
        open_in("window-31", "t-1", file.to_string_lossy().into_owned())
            .await
            .unwrap_err(),
        "That folder is gone."
    );

    tracked().insert(
        "t-taken".into(),
        Tracked {
            window: "window-32".into(),
            expected: 0,
            text: Utf8Stream::default(),
            catching_up: false,
        },
    );
    assert_eq!(
        project_terminal_write(fixture.webview("window-31"), "t-taken".into(), "x".into())
            .await
            .unwrap_err(),
        ELSEWHERE
    );
    assert_eq!(
        project_terminal_close(fixture.webview("window-31"), "t-taken".into())
            .await
            .unwrap_err(),
        ELSEWHERE
    );
    assert_eq!(
        project_terminal_write(fixture.webview("window-31"), "t-none".into(), "x".into())
            .await
            .unwrap_err(),
        GONE
    );
    assert!(
        project_terminal_resize(fixture.webview("window-31"), "t-none".into(), 100, 40)
            .await
            .is_ok()
    );
    close_window("window-32");
    assert!(!tracked().contains_key("t-taken"));
    let info = project_terminal_host_info(fixture.webview("window-31")).unwrap();
    assert_eq!(info.platform, std::env::consts::OS);
    assert!(!info.shell_path.is_empty());
}

#[test]
fn a_terminal_gets_the_engines_folders_and_a_utf8_locale() {
    assert!(!locale().is_empty());
    assert!(!shell().is_empty());
    assert_eq!(engine_folders().len(), 4);
    assert!(terminal_env().iter().any(|(name, _)| name == "PATH"));
}

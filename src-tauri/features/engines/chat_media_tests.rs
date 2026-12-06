use tauri::test::MockRuntime;
use tauri::Manager;

use super::*;

struct Chat {
    app: tauri::App<MockRuntime>,
    _data: tempfile::TempDir,
    folder: PathBuf,
    outside: PathBuf,
}

impl Chat {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let root = data.path().canonicalize().unwrap();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        app.manage(MistyRuntime::new_with_data_root(Some(root.clone())));
        tauri::WebviewWindowBuilder::new(&app, "window-1", tauri::WebviewUrl::default())
            .build()
            .unwrap();
        let folder = root.join("project");
        std::fs::create_dir_all(folder.join("media")).unwrap();
        std::fs::write(folder.join("media").join("clip.mp4"), b"clip").unwrap();
        let outside = root.join("secret.txt");
        std::fs::write(&outside, b"secret").unwrap();
        Self {
            app,
            _data: data,
            folder,
            outside,
        }
    }

    fn link(&self) {
        let db = self.app.state::<MistyRuntime>().environment.store();
        let folder = self.folder.to_string_lossy();
        db.connect()
            .unwrap()
            .execute(
                "INSERT INTO project_chat_branches (account, conversation, project_id, branch, mode, folder)
                 VALUES ('acct', 'chat', 'p1', 'acct/b1', 'direct', ?1)",
                [folder.as_ref()],
            )
            .unwrap();
    }

    async fn load(&self, path: &str) -> Result<tauri::ipc::Response, String> {
        chat_media_load(
            self.app.get_webview("window-1").unwrap(),
            self.app.state::<MistyRuntime>(),
            "acct".into(),
            "chat".into(),
            path.into(),
        )
        .await
    }
}

#[tokio::test]
async fn media_loads_only_from_the_chat_s_own_folder() {
    let chat = Chat::new();
    assert_eq!(
        chat.load("media/clip.mp4").await.err().unwrap(),
        "This chat has no folder on this computer yet."
    );
    chat.link();
    assert!(chat.load("media/clip.mp4").await.is_ok());
    let whole = chat.folder.join("media").join("clip.mp4");
    assert!(chat.load(&whole.to_string_lossy()).await.is_ok());
    let refused = "Only files in this chat's own folder can be added to Media.";
    assert_eq!(
        chat.load(&chat.outside.to_string_lossy())
            .await
            .err()
            .unwrap(),
        refused
    );
    assert_eq!(chat.load("../secret.txt").await.err().unwrap(), refused);
    assert_eq!(
        chat.load("media/missing.mp4").await.err().unwrap(),
        refused,
        "a file that isn't there can't be shown inside"
    );
    assert_eq!(chat.load("").await.err().unwrap(), refused);
}

#[tokio::test]
async fn another_window_can_t_load_a_chat_s_media() {
    let chat = Chat::new();
    chat.link();
    tauri::WebviewWindowBuilder::new(&chat.app, "settings", tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let refused = chat_media_load(
        chat.app.get_webview("settings").unwrap(),
        chat.app.state::<MistyRuntime>(),
        "acct".into(),
        "chat".into(),
        "media/clip.mp4".into(),
    )
    .await;
    assert_eq!(
        refused.err().unwrap(),
        "Only a profile's window can do this."
    );
}

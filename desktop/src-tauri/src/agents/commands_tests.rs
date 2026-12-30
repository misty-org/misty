use tauri::test::MockRuntime;
use tauri::Manager;

use super::*;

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
}

#[tokio::test]
async fn this_computer_describes_itself() {
    let fixture = Fixture::new();
    let state = fixture.app.state::<MistyRuntime>();
    assert!(agents_device_snapshot(state).await.unwrap().is_object());
}

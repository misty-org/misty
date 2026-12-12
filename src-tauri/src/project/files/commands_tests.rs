use std::path::PathBuf;

use tauri::test::MockRuntime;

use super::*;
use crate::app::runtime::MistyRuntime;

const ACCOUNT: &str = "acct-files";

struct Fixture {
    app: tauri::App<MockRuntime>,
    _data: tempfile::TempDir,
    folder: PathBuf,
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
        for label in ["window-1", "settings"] {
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

    fn app(&self) -> tauri::AppHandle<MockRuntime> {
        self.app.handle().clone()
    }

    fn webview(&self) -> tauri::Webview<MockRuntime> {
        self.app.get_webview("window-1").unwrap()
    }

    fn other(&self) -> tauri::Webview<MockRuntime> {
        self.app.get_webview("settings").unwrap()
    }

    fn at(&self, name: &str) -> String {
        self.folder.join(name).to_string_lossy().into_owned()
    }
}

#[tokio::test]
async fn only_a_profile_window_reaches_only_linked_folders() {
    let fixture = Fixture::new();
    std::fs::write(fixture.folder.join("a.txt"), b"a").unwrap();
    assert_eq!(
        project_read_file(
            fixture.app(),
            fixture.other(),
            ACCOUNT.into(),
            fixture.at("a.txt")
        )
        .await
        .err()
        .as_deref(),
        Some("Only a profile's window can do this.")
    );
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("b.txt"), b"b").unwrap();
    for asked in [
        "relative/a.txt".to_owned(),
        outside.path().join("b.txt").to_string_lossy().into_owned(),
    ] {
        assert_eq!(
            project_read_file(fixture.app(), fixture.webview(), ACCOUNT.into(), asked)
                .await
                .err()
                .as_deref(),
            Some("That path isn't in a linked folder.")
        );
    }
    assert!(project_read_file(
        fixture.app(),
        fixture.webview(),
        "acct-other".into(),
        fixture.at("a.txt")
    )
    .await
    .is_err());
}

#[tokio::test]
async fn a_linked_folder_is_listed_read_and_written() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.folder.join("src")).unwrap();
    std::fs::write(fixture.folder.join("readme.md"), b"# hi").unwrap();
    std::fs::write(fixture.folder.join(".DS_Store"), b"x").unwrap();
    let listed = project_list_dir(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.folder.to_string_lossy().into_owned(),
        Some(fixture.folder.to_string_lossy().into_owned()),
    )
    .await
    .unwrap();
    let names: Vec<&str> = listed.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, vec!["src", "readme.md"]);

    project_write_file(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("readme.md"),
        "# changed".into(),
    )
    .await
    .unwrap();
    let read = project_read_file(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("readme.md"),
    )
    .await
    .unwrap();
    assert_eq!(read.text.as_deref(), Some("# changed"));
    assert_eq!(read.kind, "text");

    assert!(project_read_bytes(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("readme.md"),
    )
    .await
    .is_ok());
    assert_eq!(
        project_read_bytes(
            fixture.app(),
            fixture.webview(),
            ACCOUNT.into(),
            fixture.at("src")
        )
        .await
        .err()
        .as_deref(),
        Some("src is a folder.")
    );
    std::fs::File::create(fixture.folder.join("huge.bin"))
        .unwrap()
        .set_len(MAX_BYTES + 1)
        .unwrap();
    assert_eq!(
        project_read_bytes(
            fixture.app(),
            fixture.webview(),
            ACCOUNT.into(),
            fixture.at("huge.bin")
        )
        .await
        .err()
        .as_deref(),
        Some("huge.bin is larger than 100 MB.")
    );
}

#[tokio::test]
async fn new_items_are_made_renamed_copied_and_pasted() {
    let fixture = Fixture::new();
    project_create_dir(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("docs"),
    )
    .await
    .unwrap();
    assert!(fixture.folder.join("docs").is_dir());
    project_create_file(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("docs/new.txt"),
    )
    .await
    .unwrap();
    assert!(project_create_file(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("docs/new.txt"),
    )
    .await
    .unwrap_err()
    .starts_with("Couldn't make "));

    std::fs::write(fixture.folder.join("docs/other.txt"), b"o").unwrap();
    let taken = project_rename(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("docs/new.txt"),
        fixture.at("docs/other.txt"),
    )
    .await
    .unwrap_err();
    assert!(taken.ends_with("already exists."));
    project_rename(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("docs/new.txt"),
        fixture.at("docs/renamed.txt"),
    )
    .await
    .unwrap();
    assert!(fixture.folder.join("docs/renamed.txt").exists());
    assert!(!fixture.folder.join("docs/new.txt").exists());

    let copy = project_duplicate(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("docs/other.txt"),
    )
    .await
    .unwrap();
    assert!(!copy.is_dir);
    assert_ne!(copy.path, fixture.at("docs/other.txt"));
    assert_eq!(std::fs::read(&copy.path).unwrap(), b"o");

    project_create_dir(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("into"),
    )
    .await
    .unwrap();
    let pasted = project_paste(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("docs"),
        fixture.at("into"),
    )
    .await
    .unwrap();
    assert!(pasted.is_dir);
    assert!(PathBuf::from(&pasted.path).join("other.txt").exists());
}

#[tokio::test]
async fn a_linked_folder_itself_is_never_trashed_from_here() {
    let fixture = Fixture::new();
    assert_eq!(
        project_trash(
            fixture.app(),
            fixture.webview(),
            ACCOUNT.into(),
            fixture.folder.to_string_lossy().into_owned(),
        )
        .await
        .err()
        .as_deref(),
        Some("A linked folder can't be moved to the trash from here.")
    );
}

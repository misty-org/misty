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
        for label in ["window-42191", "settings"] {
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
        crate::agents::run_control::windows::note_window("window-42191", ACCOUNT);
        self.app.get_webview("window-42191").unwrap()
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
            fixture.at("a.txt"),
            None,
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
            project_read_file(
                fixture.app(),
                fixture.webview(),
                ACCOUNT.into(),
                asked,
                None
            )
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
        fixture.at("a.txt"),
        None,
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
        None,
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
        None,
        None,
    )
    .await
    .unwrap();
    let read = project_read_file(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("readme.md"),
        None,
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
        None,
        None,
    )
    .await
    .is_ok());
    assert_eq!(
        project_read_bytes(
            fixture.app(),
            fixture.webview(),
            ACCOUNT.into(),
            fixture.at("src"),
            None,
            None,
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
            fixture.at("huge.bin"),
            None,
            None,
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

#[tokio::test]
async fn blame_requires_a_person_window_and_a_linked_file_in_the_same_account() {
    let fixture = Fixture::new();
    std::fs::write(fixture.folder.join("sample.txt"), "one\n").unwrap();
    let lookup = |view, account: &str, path| {
        blame::project_line_blame(fixture.app(), view, account.to_owned(), path, 1, true)
    };
    assert!(lookup(fixture.other(), ACCOUNT, fixture.at("sample.txt"))
        .await
        .is_err());
    assert!(lookup(fixture.webview(), "other", fixture.at("sample.txt"))
        .await
        .is_err());
    assert!(
        lookup(fixture.webview(), ACCOUNT, fixture.at("../sample.txt"))
            .await
            .is_err()
    );
    assert!(lookup(fixture.webview(), ACCOUNT, fixture.at("sample.txt"))
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn workspace_access_stays_inside_one_approved_worktree() {
    let fixture = Fixture::new();
    let base = fixture.at("feature");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::create_dir_all(fixture.at("feature-new")).unwrap();
    std::fs::write(fixture.at("feature/file"), "right").unwrap();
    std::fs::write(fixture.at("feature-new/file"), "sibling").unwrap();
    std::fs::write(fixture.at("feature/.git"), "metadata").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(fixture.at("feature-new"), fixture.at("feature/link")).unwrap();
    let indexed = search::project_file_index(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        base.clone(),
        Some(base.clone()),
    )
    .await
    .unwrap();
    assert_eq!(
        indexed
            .iter()
            .map(|row| row.rel.as_str())
            .collect::<Vec<_>>(),
        vec!["file"]
    );
    assert!(search::project_file_index(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("feature-new"),
        Some(base.clone())
    )
    .await
    .is_err());
    let rows = project_list_dir(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        base.clone(),
        None,
        Some(base.clone()),
    )
    .await
    .unwrap();
    assert_eq!(
        rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
        vec!["file"]
    );
    let read = |file: &str| {
        project_read_file(
            fixture.app(),
            fixture.webview(),
            ACCOUNT.into(),
            fixture.at(file),
            Some(base.clone()),
        )
    };
    assert_eq!(
        read("feature/file").await.unwrap().text.as_deref(),
        Some("right")
    );
    for path in [
        "feature/.git",
        "feature-new/file",
        "feature/../feature-new/file",
        "feature/link/file",
    ] {
        assert!(read(path).await.is_err());
        assert!(project_read_bytes(
            fixture.app(),
            fixture.webview(),
            ACCOUNT.into(),
            fixture.at(path),
            Some(base.clone()),
            None,
        )
        .await
        .is_err());
    }
    assert!(project_list_dir(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("feature-new"),
        None,
        Some(base.clone())
    )
    .await
    .is_err());
    assert!(project_read_file(
        fixture.app(),
        fixture.webview(),
        "other".into(),
        fixture.at("feature/file"),
        Some(base.clone())
    )
    .await
    .is_err());
    assert!(project_read_file(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("feature/file"),
        Some(String::new())
    )
    .await
    .is_err());
    assert!(project_read_file(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        fixture.at("feature-new/file"),
        None
    )
    .await
    .is_ok());
}

#[tokio::test]
async fn workspace_save_rechecks_the_root_and_original_bytes() {
    let f = Fixture::new();
    std::fs::create_dir_all(f.at("work")).unwrap();
    std::fs::write(f.at("work/source.txt"), b"orig").unwrap();
    std::fs::write(f.at("other.txt"), b"orig").unwrap();
    let write = |relative: &str, previous: &str, content: &str| {
        project_write_file(
            f.app(),
            f.webview(),
            ACCOUNT.into(),
            f.at(relative),
            content.into(),
            Some(f.at("work")),
            Some(previous.into()),
        )
    };
    assert!(write("other.txt", "orig", "no").await.is_err());
    assert!(write("work/new.txt", "", "no").await.is_err());
    assert!(write("work/source.txt", "orig", "new\0").await.is_err());
    assert!(project_write_file(
        f.app(),
        f.webview(),
        ACCOUNT.into(),
        f.at("work/source.txt"),
        "bad".into(),
        Some(f.at("work")),
        None
    )
    .await
    .is_err());
    let (a, b) = tokio::join!(
        write("work/source.txt", "orig", "save"),
        write("work/source.txt", "orig", "peer")
    );
    assert_ne!(a.is_ok(), b.is_ok());
    assert!(write("work/source.txt", "orig", "late").await.is_err());
    assert_eq!(
        std::fs::read_to_string(f.at("work/source.txt")).unwrap(),
        if a.is_ok() { "save" } else { "peer" }
    );
    assert_eq!(std::fs::read_to_string(f.at("other.txt")).unwrap(), "orig");
    assert_eq!(std::fs::read_dir(f.at("work")).unwrap().count(), 1);
}

#[test]
fn workspace_dirty_is_bound_to_the_originating_person_window() {
    use workspace_save::{dirty_count, project_workspace_dirty, set_dirty};
    let f = Fixture::new();
    assert!(project_workspace_dirty(f.other(), true).is_err());
    project_workspace_dirty(f.webview(), true).unwrap();
    assert_eq!(dirty_count(Some("window-42191")), 1);
    set_dirty("window-2", true);
    project_workspace_dirty(f.webview(), false).unwrap();
    assert_eq!(dirty_count(Some("window-42191")), 0);
    assert_eq!(dirty_count(Some("window-2")), 1);
    assert!(dirty_count(None) > 0);
    set_dirty("window-2", false);
}

#[tokio::test]
async fn workspace_text_search_is_scoped_to_one_verified_checkout_and_account() {
    let fixture = Fixture::new();
    let root = fixture.at("tree");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(fixture.at("tree/inside.md"), "hello local").unwrap();
    std::fs::write(fixture.at("other.md"), "hello secret").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(fixture.at("other.md"), fixture.at("tree/link.md")).unwrap();
    let search = |account: &str, path: String| {
        search::project_search_text(
            fixture.app(),
            fixture.webview(),
            account.into(),
            path,
            "hello".into(),
            Some(root.clone()),
            None,
        )
    };
    let hits = search(ACCOUNT, root.clone()).await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "inside.md");
    assert_eq!(hits[0].column, Some(1));
    assert!(search(ACCOUNT, fixture.at("other.md")).await.is_err());
    assert!(search("another", root.clone()).await.is_err());
    let legacy = search::project_search_text(
        fixture.app(),
        fixture.webview(),
        ACCOUNT.into(),
        root.clone(),
        "hello".into(),
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(legacy.len(), 1);
    assert_eq!(legacy[0].path, fixture.at("tree/inside.md"));
    assert_eq!(legacy[0].column, None);
}

#[tokio::test]
async fn workspace_watcher_verifies_owner_root_revision_and_cancel_before_signalling() {
    use super::workspace_watch::{project_workspace_file_changed as watch, Signal};
    let f = Fixture::new();
    let root = f.folder.to_string_lossy().into_owned();
    let path = f.at("notes.txt");
    std::fs::write(&path, "first").unwrap();
    let disk = project_read_file(
        f.app(),
        f.webview(),
        ACCOUNT.into(),
        path.clone(),
        Some(root.clone()),
    )
    .await
    .unwrap();
    let revision = disk.revision.unwrap();
    assert_eq!(revision, blake3::hash(b"first").to_hex().to_string());
    let t3 = project_read_file(f.app(), f.webview(), ACCOUNT.into(), path.clone(), None)
        .await
        .unwrap();
    assert!(t3.revision.is_none());
    let lease = uuid::Uuid::new_v4().to_string();
    assert!(watch(
        f.app(),
        f.webview(),
        ACCOUNT.into(),
        root.clone(),
        root.clone(),
        lease.clone(),
        Some(revision.clone())
    )
    .await
    .is_err());
    let read = |window, account: &str, root: &str, revision| {
        watch(
            f.app(),
            window,
            account.into(),
            root.into(),
            path.clone(),
            lease.clone(),
            revision,
        )
    };
    assert!(read(f.other(), ACCOUNT, &root, Some(revision.clone()))
        .await
        .is_err());
    assert!(read(f.webview(), "other", &root, Some(revision.clone()))
        .await
        .is_err());
    assert!(read(
        f.webview(),
        ACCOUNT,
        &f.at("elsewhere"),
        Some(revision.clone())
    )
    .await
    .is_err());
    assert!(read(f.webview(), ACCOUNT, &root, Some("bad".into()))
        .await
        .is_err());
    std::fs::write(&path, "other").unwrap();
    assert_eq!(
        read(f.webview(), ACCOUNT, &root, Some(revision))
            .await
            .unwrap(),
        Signal::Changed
    );
    let live = read(
        f.webview(),
        ACCOUNT,
        &root,
        Some(blake3::hash(b"other").to_hex().to_string()),
    );
    let stop = async {
        tokio::time::sleep(std::time::Duration::from_millis(70)).await;
        assert_eq!(
            read(f.webview(), ACCOUNT, &root, None).await.unwrap(),
            Signal::Cancelled
        );
    };
    let (result, _) = tokio::join!(live, stop);
    assert_eq!(result.unwrap(), Signal::Cancelled);
    let current = blake3::hash(b"other").to_hex().to_string();
    let live = read(f.webview(), ACCOUNT, &root, Some(current.clone()));
    let revoke = async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let store = f.app.state::<MistyRuntime>().environment.store();
        assert!(!crate::engines::store::remove_project(&store, ACCOUNT, &root).unwrap());
        std::fs::write(&path, "private").unwrap();
    };
    let (result, _) = tokio::join!(live, revoke);
    assert_eq!(
        result.unwrap_err(),
        "This workspace file cannot be monitored."
    );
}

#[tokio::test]
async fn workspace_watch_detects_atomic_replacement_and_removal() {
    use super::workspace_watch::{project_workspace_file_changed as watch, Signal};
    let f = Fixture::new();
    let root = f.folder.to_string_lossy().into_owned();
    let path = f.at("notes.txt");
    std::fs::write(&path, "first").unwrap();
    let observe = |expected: &[u8]| {
        watch(
            f.app(),
            f.webview(),
            ACCOUNT.into(),
            root.clone(),
            path.clone(),
            uuid::Uuid::new_v4().to_string(),
            Some(blake3::hash(expected).to_hex().to_string()),
        )
    };
    let swap = async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        std::fs::write(f.at("swap.txt"), "other").unwrap();
        std::fs::rename(f.at("swap.txt"), &path).unwrap();
    };
    let (result, _) = tokio::join!(observe(b"first"), swap);
    assert_eq!(result.unwrap(), Signal::Changed);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(observe(b"other").await.unwrap(), Signal::Changed);
}

#[tokio::test]
async fn dataset_pages_require_a_live_workspace_and_a_bounded_unchanged_file() {
    use workspace_range::DatasetRange;
    let f = Fixture::new();
    let root = f.folder.to_string_lossy().into_owned();
    let path = f.at("values.CSV");
    let mut content = vec![b'0'; MAX_READ_BYTES];
    content.extend_from_slice(b",one\n");
    std::fs::write(&path, &content).unwrap();
    let read = |workspace_root| {
        project_read_file(
            f.app(),
            f.webview(),
            ACCOUNT.into(),
            path.clone(),
            workspace_root,
        )
    };
    assert!(read(None).await.unwrap().range_revision.is_none());
    let file = read(Some(root.clone())).await.unwrap();
    assert!(file.truncated && file.revision.is_none());
    let page = DatasetRange {
        offset: MAX_READ_BYTES as u64,
        length: 5,
        revision: file.range_revision.unwrap(),
    };
    assert_eq!(
        workspace_range::read(Path::new(&path), page.clone()).unwrap(),
        b",one\n"
    );
    let request = |window, account: &str, checkout, page| {
        project_read_bytes(
            f.app(),
            window,
            account.to_string(),
            path.clone(),
            checkout,
            Some(page),
        )
    };
    let get = |page| request(f.webview(), ACCOUNT, Some(root.clone()), page);
    assert!(get(page.clone()).await.is_ok());
    for (offset, length) in [(0, 0), (0, 256 * 1024)] {
        assert!(get(DatasetRange {
            offset,
            length,
            ..page.clone()
        })
        .await
        .is_ok());
    }
    for (offset, length) in [(page.offset, 6), (1, 0), (0, 256 * 1024 + 1), (u64::MAX, 2)] {
        assert!(get(DatasetRange {
            offset,
            length,
            ..page.clone()
        })
        .await
        .is_err());
    }
    assert!(
        request(f.other(), ACCOUNT, Some(root.clone()), page.clone())
            .await
            .is_err()
    );
    assert!(
        request(f.webview(), "other", Some(root.clone()), page.clone())
            .await
            .is_err()
    );
    assert!(request(f.webview(), ACCOUNT, None, page.clone())
        .await
        .is_err());
    std::fs::write(f.at("other.tsv"), &content).unwrap();
    assert!(workspace_range::read(&f.folder.join("other.tsv"), page.clone()).is_err());
    std::fs::write(&path, [content, b"new".to_vec()].concat()).unwrap();
    assert!(get(page.clone()).await.is_err());
    let fresh = read(Some(root.clone()))
        .await
        .unwrap()
        .range_revision
        .unwrap();
    let store = f.app.state::<MistyRuntime>().environment.store();
    crate::engines::store::remove_project(&store, ACCOUNT, &root).unwrap();
    assert!(get(DatasetRange {
        revision: fresh,
        ..page
    })
    .await
    .is_err());
}

#[tokio::test]
async fn workspace_mutations_require_the_window_account_and_listed_revision() {
    use workspace_mutation::{project_workspace_mutate as mutate, Mutation};
    let f = Fixture::new();
    let root = f.at("work");
    std::fs::create_dir(&root).unwrap();
    let new = || Mutation::CreateFile {
        relative: "new".into(),
    };
    assert!(mutate(f.other(), ACCOUNT.into(), root.clone(), new())
        .await
        .is_err());
    assert!(mutate(f.webview(), "wrong".into(), root.clone(), new())
        .await
        .is_err());
    mutate(f.webview(), ACCOUNT.into(), root.clone(), new())
        .await
        .unwrap();
    let entries = project_list_dir(
        f.app(),
        f.webview(),
        ACCOUNT.into(),
        root.clone(),
        None,
        Some(root.clone()),
    )
    .await
    .unwrap();
    let token = entries[0].mutation_revision.clone().unwrap();
    let rename = || Mutation::Rename {
        relative: "new".into(),
        name: "reviewed".into(),
        expected: token.clone(),
    };
    let other = "window-81213";
    crate::agents::run_control::windows::note_window(other, ACCOUNT);
    workspace_save::set_dirty(other, true);
    let refused = mutate(f.webview(), ACCOUNT.into(), root.clone(), rename()).await;
    workspace_save::set_dirty(other, false);
    assert!(refused.unwrap_err().contains("other Misty window"));
    mutate(f.webview(), ACCOUNT.into(), root.clone(), rename())
        .await
        .unwrap();
    assert!(std::path::Path::new(&f.at("work/reviewed")).is_file());
    assert!(mutate(f.webview(), ACCOUNT.into(), root, rename())
        .await
        .is_err());
}

#[tokio::test]
async fn workspace_maintenance_requires_the_linked_window_account() {
    use crate::project::maintenance::project_workspace_maintenance as inspect;
    let f = Fixture::new();
    let root = f.folder.to_string_lossy().to_string();
    let denied = tempfile::tempdir().unwrap();
    let outside = denied.path().canonicalize().unwrap();
    assert!(inspect(f.other(), ACCOUNT.into(), root.clone()).await.is_err());
    assert!(inspect(f.webview(), "wrong".into(), root.clone()).await.is_err());
    assert!(inspect(f.webview(), ACCOUNT.into(), outside.to_string_lossy().into()).await.is_err());
    assert!(inspect(f.webview(), ACCOUNT.into(), root).await.unwrap().is_none());
}

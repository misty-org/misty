use tauri::test::MockRuntime;
use tauri::Manager;

use super::*;

struct Fixture {
    app: tauri::App<MockRuntime>,
    _data: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let root = data.path().canonicalize().unwrap();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        app.manage(MistyRuntime::new_with_data_root(Some(root.clone())));
        for label in ["window-1", "settings"] {
            tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        }
        Self {
            app,
            _data: data,
            root,
        }
    }

    fn webview(&self) -> tauri::Webview<MockRuntime> {
        self.app.get_webview("window-1").unwrap()
    }

    fn state(&self) -> State<'_, MistyRuntime> {
        self.app.state::<MistyRuntime>()
    }

    fn db(&self) -> database::store::Store {
        self.state().environment.store()
    }

    fn home(&self, id: &str) -> PathBuf {
        root(&self.state().environment.misty_root()).join(id)
    }

    fn run(&self, id: &str, space: &str, lanes: i64) -> Vec<Row> {
        let home = self.home(id);
        let project = self.root.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let rows: Vec<Row> = (1..=lanes)
            .map(|lane| {
                let path = home.join(lane.to_string());
                std::fs::create_dir_all(&path).unwrap();
                Row {
                    account: "acct".into(),
                    multirun: id.into(),
                    lane,
                    space: space.into(),
                    folder: project.to_string_lossy().into_owned(),
                    path: path.to_string_lossy().into_owned(),
                    branch: branch_name(id, lane),
                    base: "ab".repeat(20),
                    agent: format!("agent-{lane}"),
                    conversation: format!("{id}-chat-{lane}"),
                    task: "Fix the build".into(),
                    kept: false,
                    created_at: 5,
                }
            })
            .collect();
        store::insert(&self.db(), &rows).unwrap();
        rows
    }
}

#[tokio::test]
async fn a_space_lists_its_own_multiruns_with_their_lanes() {
    let fixture = Fixture::new();
    fixture.run("0123456789", "personal", 2);
    fixture.run("abcdef0123", "team", 1);
    let personal = multirun_list(
        fixture.webview(),
        fixture.state(),
        "acct".into(),
        " ".into(),
    )
    .await
    .unwrap();
    assert_eq!(personal.len(), 1);
    assert_eq!(personal[0].id, "0123456789");
    assert_eq!(personal[0].task, "Fix the build");
    let lanes: Vec<(i64, &str)> = personal[0]
        .lanes
        .iter()
        .map(|lane| (lane.index, lane.agent_id.as_str()))
        .collect();
    assert_eq!(lanes, [(1, "agent-1"), (2, "agent-2")]);
    let team = multirun_list(
        fixture.webview(),
        fixture.state(),
        "acct".into(),
        "team".into(),
    )
    .await
    .unwrap();
    assert_eq!(team.len(), 1);
    assert!(multirun_list(
        fixture.webview(),
        fixture.state(),
        "other".into(),
        "team".into()
    )
    .await
    .unwrap()
    .is_empty());
    assert!(multirun_list(
        fixture.webview(),
        fixture.state(),
        "acct".into(),
        "a\u{7}b".into()
    )
    .await
    .is_err());
    let refused = multirun_list(
        fixture.app.get_webview("settings").unwrap(),
        fixture.state(),
        "acct".into(),
        "team".into(),
    )
    .await;
    assert_eq!(
        refused.err().unwrap(),
        "Only a profile's window can do this."
    );
}

#[tokio::test]
async fn a_thread_finds_its_lane_by_its_conversation() {
    let fixture = Fixture::new();
    let rows = fixture.run("0123456789", "personal", 2);
    let lane = thread_lane_of(
        fixture.webview(),
        fixture.state(),
        "acct".into(),
        "0123456789-chat-2".into(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(lane.multirun, "0123456789");
    assert_eq!(lane.lane, 2);
    assert_eq!(lane.folder, rows[1].path);
    assert_eq!(lane.branch, rows[1].branch);
    assert_eq!(lane.project, rows[1].folder);
    assert!(thread_lane_of(
        fixture.webview(),
        fixture.state(),
        "acct".into(),
        "elsewhere".into()
    )
    .await
    .unwrap()
    .is_none());
}

#[tokio::test]
async fn changes_need_a_lane_of_a_multirun_with_its_folder() {
    let fixture = Fixture::new();
    let rows = fixture.run("0123456789", "personal", 1);
    let changes = |lane: i64| {
        multirun_changes(
            fixture.webview(),
            fixture.state(),
            "acct".into(),
            "0123456789".into(),
            lane,
        )
    };
    assert_eq!(
        changes(3).await.err().unwrap(),
        "That run isn't part of a multi-run on this computer."
    );
    std::fs::remove_dir_all(&rows[0].path).unwrap();
    assert_eq!(
        changes(1).await.err().unwrap(),
        "This run's folder is gone."
    );
}

#[tokio::test]
async fn discarding_a_multirun_takes_down_its_folders_and_forgets_it() {
    let fixture = Fixture::new();
    let rows = fixture.run("0123456789", "personal", 2);
    let kept = fixture.run("abcdef0123", "personal", 1);
    let discard =
        |id: &str| multirun_discard(fixture.webview(), fixture.state(), "acct".into(), id.into());
    assert_eq!(
        discard("../escape").await.unwrap_err(),
        "That isn't a multi-run on this computer."
    );
    discard("ffffffffff").await.unwrap();

    discard("0123456789").await.unwrap();
    assert!(!fixture.home("0123456789").exists());
    assert!(!Path::new(&rows[0].path).exists());
    assert!(store::of_run(&fixture.db(), "acct", "0123456789")
        .unwrap()
        .is_empty());
    assert!(Path::new(&kept[0].path).is_dir(), "other multiruns stay");
    assert!(Path::new(&rows[0].folder).is_dir(), "the project stays");
    assert_eq!(
        store::of_run(&fixture.db(), "acct", "abcdef0123")
            .unwrap()
            .len(),
        1
    );
}

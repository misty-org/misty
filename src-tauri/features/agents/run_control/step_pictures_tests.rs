use std::path::PathBuf;

use serde_json::json;
use tauri::test::MockRuntime;

use super::*;

pub(crate) struct Fixture {
    _directory: tempfile::TempDir,
    pub(crate) app: tauri::App<MockRuntime>,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        let fixture = Self::bare();
        fixture
            .app
            .manage(crate::app::runtime::MistyRuntime::new_with_data_root(Some(
                fixture._directory.path().to_path_buf(),
            )));
        fixture
    }

    pub(crate) fn bare() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        Self {
            _directory: directory,
            app,
        }
    }

    pub(crate) fn handle(&self) -> AppHandle<MockRuntime> {
        self.app.handle().clone()
    }

    pub(crate) fn store(&self) -> database::store::Store {
        store_of(self.app.handle()).unwrap()
    }

    pub(crate) fn pictures(&self) -> PathBuf {
        folder(self.app.handle()).unwrap()
    }

    pub(crate) fn window(&self, label: &str, account: &str) -> Webview<MockRuntime> {
        if !account.is_empty() {
            super::super::windows::note_window(label, account);
        }
        let window =
            tauri::WebviewWindowBuilder::new(&self.app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        let webview: &Webview<MockRuntime> = window.as_ref();
        webview.clone()
    }

    pub(crate) fn start(&self, run: &str, account: &str, parent: &str) {
        let connection = self.store().connect().unwrap();
        let mut body = json!({ "account": account, "conversation_id": "c1" });
        if !parent.is_empty() {
            body["parent_run_id"] = json!(parent);
        }
        super::super::run_ledger::record_start(&connection, run, &body, 1).unwrap();
        super::super::run_steps::record_start(&connection, run, parent, 1).unwrap();
    }

    pub(crate) fn step(&self, run: &str, call: &str, tool: &str) {
        let connection = self.store().connect().unwrap();
        let started =
            json!({ "type": "tool.started", "toolCallId": call, "toolName": tool, "args": {} });
        let completed = json!({ "type": "tool.completed", "toolCallId": call, "toolName": tool });
        super::super::run_steps::record_event(&connection, run, &started, 2).unwrap();
        super::super::run_steps::record_event(&connection, run, &completed, 3).unwrap();
    }
}

pub(crate) fn keep(store: &database::store::Store, base: &std::path::Path, run: &str, call: &str) {
    keep_picture(store, base, run, call, b"jpeg").unwrap();
}

fn picture_of(store: &database::store::Store, root: &str, call: &str) -> String {
    store
        .connect()
        .unwrap()
        .query_row(
            "SELECT picture FROM agent_run_steps WHERE run_id = ?1 AND call_id = ?2",
            params![root, call],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn names_keep_only_safe_characters_and_stay_short() {
    assert_eq!(safe("run-1_a"), "run-1_a");
    assert_eq!(safe("../a b/c"), "___a_b_c");
    assert_eq!(safe(&"x".repeat(500)).len(), 120);
}

#[test]
fn only_finished_browser_steps_are_pictured() {
    assert!(is_browser_tool("browser.click"));
    assert!(is_browser_tool("mcp__misty__browser.navigate"));
    assert!(is_browser_tool("browser_snapshot"));
    assert!(!is_browser_tool("Edit"));
    assert!(!is_browser_tool("mcp__misty__files.read"));
    let event =
        |kind: &str, tool: &str| json!({ "type": kind, "toolName": tool, "toolCallId": "c1" });
    assert_eq!(
        wanted("sp-started", &event("tool.started", "browser.click")),
        None
    );
    assert_eq!(wanted("sp-edit", &event("tool.completed", "Edit")), None);
    assert_eq!(
        wanted("sp-done", &event("tool.completed", "browser.click")).as_deref(),
        Some("c1")
    );
    assert_eq!(
        wanted("sp-failed", &event("tool.failed", "browser.click")).as_deref(),
        Some("c1")
    );
}

#[test]
fn a_run_is_pictured_at_most_once_in_a_while() {
    let event = json!({ "type": "tool.completed", "toolName": "browser.click", "toolCallId": "c" });
    assert!(wanted("sp-often", &event).is_some());
    assert!(wanted("sp-often", &event).is_none());
    assert!(wanted("sp-other", &event).is_some());
}

#[test]
fn a_kept_picture_goes_under_the_run_that_started_it() {
    let fixture = Fixture::new();
    fixture.start("root-1", "me", "");
    fixture.start("child-1", "me", "root-1");
    fixture.step("child-1", "c1", "browser.click");
    let (store, base) = (fixture.store(), fixture.pictures());
    assert!(keep_picture(&store, &base, "child-1", "c1", b"jpeg").is_some());
    let name = picture_of(&store, "root-1", "child-1:c1");
    assert!(name.ends_with(".jpg"));
    assert_eq!(
        std::fs::read(base.join("root-1").join(&name)).unwrap(),
        b"jpeg"
    );
    assert!(!base.join("child-1").exists());
}

#[test]
fn a_picture_of_an_unknown_step_is_not_kept() {
    let fixture = Fixture::new();
    let (store, base) = (fixture.store(), fixture.pictures());
    assert!(keep_picture(&store, &base, "nobody", "c1", b"jpeg").is_none());
    assert!(!base.exists());
}

#[test]
fn pruning_keeps_only_folders_of_known_runs() {
    let fixture = Fixture::new();
    fixture.start("kept-run", "me", "");
    fixture.step("kept-run", "c1", "browser.click");
    let base = fixture.pictures();
    std::fs::create_dir_all(base.join("kept-run")).unwrap();
    std::fs::create_dir_all(base.join("gone-run")).unwrap();
    prune(fixture.app.handle());
    assert!(base.join("kept-run").exists());
    assert!(!base.join("gone-run").exists());
    forget_run(fixture.app.handle(), "kept-run");
    assert!(!base.join("kept-run").exists());
}

#[test]
fn without_misty_running_nothing_is_kept_or_pruned() {
    let fixture = Fixture::bare();
    assert!(folder(fixture.app.handle()).is_none());
    assert!(store_of(fixture.app.handle()).is_none());
    prune(fixture.app.handle());
    forget_run(fixture.app.handle(), "any");
}

#[tokio::test]
async fn a_step_picture_is_read_only_by_its_own_window() {
    let fixture = Fixture::new();
    fixture.start("read-1", "me", "");
    fixture.step("read-1", "c1", "browser.click");
    let (store, base) = (fixture.store(), fixture.pictures());
    keep_picture(&store, &base, "read-1", "c1", b"\xff\xd8pic").unwrap();
    let name = picture_of(&store, "read-1", "read-1:c1");
    let read = |label: &str, account: &str, picture: &str| {
        agent_run_step_picture(
            fixture.handle(),
            fixture.window(label, account),
            "read-1".into(),
            picture.into(),
        )
    };
    assert_eq!(
        read("settings", "", &name).await.unwrap_err(),
        "Only a profile's window can read a run's pictures."
    );
    assert_eq!(
        read("window-7101", "me", "../secret.jpg")
            .await
            .unwrap_err(),
        "That isn't a step's picture."
    );
    assert_eq!(
        read("window-7102", "someone-else", &name)
            .await
            .unwrap_err(),
        "That picture is gone."
    );
    let data = read("window-7103", "me", &name).await.unwrap();
    assert_eq!(data, "data:image/jpeg;base64,/9hwaWM=");
    std::fs::remove_file(base.join("read-1").join(&name)).unwrap();
    assert_eq!(
        read("window-7104", "me", &name).await.unwrap_err(),
        "That picture is gone."
    );
}

#[tokio::test]
async fn a_step_picture_waits_for_misty_to_start() {
    let fixture = Fixture::bare();
    let result = agent_run_step_picture(
        fixture.handle(),
        fixture.window("window-7105", "me"),
        "r".into(),
        "abc.jpg".into(),
    )
    .await;
    assert_eq!(result.unwrap_err(), "Misty is still starting.");
}

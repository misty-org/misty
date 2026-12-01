use tauri::test::MockRuntime;
use tauri::Manager;

use super::*;
use crate::engines::support::event_sink::{Emit, EventSink};

struct Quiet;

impl Emit for Quiet {
    fn emit_json(&self, _: &str, _: &str) {}
}

struct Fixture {
    app: tauri::App<MockRuntime>,
    data: tempfile::TempDir,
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
        let db = Arc::new(
            super::super::support::db::Db::open_at(&data.path().join("engines.db")).unwrap(),
        );
        app.manage(EngineState {
            db,
            sink: EventSink::new(Arc::new(Quiet)),
            processes: Arc::new(super::super::ProcessRegistry::default()),
        });
        for label in ["window-1", "settings"] {
            tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        }
        Self { app, data }
    }

    fn webview(&self) -> tauri::Webview<MockRuntime> {
        self.app.get_webview("window-1").unwrap()
    }

    fn state(&self) -> State<'_, EngineState> {
        self.app.state::<EngineState>()
    }

    fn session(&self, session_id: &str, lines: &[serde_json::Value]) {
        let file = self.data.path().join(format!("{session_id}.jsonl"));
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        std::fs::write(&file, text).unwrap();
        self.state()
            .db
            .0
            .lock()
            .execute(
                "INSERT INTO cli_sessions(engine, session_id, workspace_path, file_path, file_size,
                     file_mtime_ms, title, updated_at, message_count)
                 VALUES('claude', ?1, '/ws', ?2, 0, 0, 'Old title', 1, 2)",
                rusqlite::params![session_id, file.to_string_lossy()],
            )
            .unwrap();
    }

    fn title(&self, session_id: &str) -> Option<String> {
        self.state()
            .db
            .0
            .lock()
            .query_row(
                "SELECT custom_title FROM cli_sessions WHERE engine='claude' AND session_id=?1",
                [session_id],
                |row| row.get(0),
            )
            .unwrap()
    }
}

#[tokio::test]
async fn a_chat_s_newest_engine_session_is_its_session() {
    let fixture = Fixture::new();
    let runtime = || fixture.app.state::<MistyRuntime>();
    let found = engine_chat_session(fixture.webview(), runtime(), "acct".into(), "chat".into())
        .await
        .unwrap();
    assert!(found.is_none());
    let db = runtime().environment.store();
    store::keep_session(&db, "acct", "chat", "codex", "/ws", "s-9").unwrap();
    let found = engine_chat_session(fixture.webview(), runtime(), "acct".into(), "chat".into())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (found.engine.as_str(), found.session_id.as_str()),
        ("codex", "s-9")
    );
    let refused = engine_chat_session(
        fixture.app.get_webview("settings").unwrap(),
        runtime(),
        "acct".into(),
        "chat".into(),
    )
    .await;
    assert_eq!(
        refused.err().unwrap(),
        "Only a profile's window can do this."
    );
}

#[tokio::test]
async fn a_session_is_renamed_and_a_blank_name_puts_its_own_back() {
    let fixture = Fixture::new();
    fixture.session("s-1", &[]);
    engine_history_rename(
        fixture.webview(),
        fixture.state(),
        "claude".into(),
        "s-1".into(),
        "  Launch plan ".into(),
    )
    .await
    .unwrap();
    assert_eq!(fixture.title("s-1").as_deref(), Some("Launch plan"));
    engine_history_rename(
        fixture.webview(),
        fixture.state(),
        "claude".into(),
        "s-1".into(),
        "   ".into(),
    )
    .await
    .unwrap();
    assert_eq!(fixture.title("s-1"), None);
    assert_eq!(
        engine_history_rename(
            fixture.webview(),
            fixture.state(),
            "claude".into(),
            "unknown".into(),
            "x".into(),
        )
        .await
        .unwrap_err(),
        "CCGUI_SESSION_NOT_FOUND"
    );
}

#[tokio::test]
async fn a_known_session_s_messages_are_read_from_its_file() {
    let fixture = Fixture::new();
    fixture.session(
        "s-2",
        &[
            serde_json::json!({ "type": "user", "timestamp": "2026-11-30T10:00:00Z",
                "message": { "role": "user", "content": "Plan the launch" } }),
            serde_json::json!({ "type": "assistant", "timestamp": "2026-11-30T10:00:05Z",
                "message": { "role": "assistant", "content": [{ "type": "text", "text": "Here it is" }] } }),
        ],
    );
    let messages = engine_history_messages(
        fixture.webview(),
        fixture.state(),
        "claude".into(),
        "s-2".into(),
    )
    .await
    .unwrap();
    let said: Vec<(&str, &str)> = messages
        .iter()
        .map(|message| (message.role.as_str(), message.text.as_str()))
        .collect();
    assert_eq!(
        said,
        [("user", "Plan the launch"), ("assistant", "Here it is")]
    );
}

#[tokio::test]
async fn searching_an_empty_history_finds_nothing() {
    let fixture = Fixture::new();
    let page = engine_history_search(
        fixture.webview(),
        fixture.state(),
        "launch".into(),
        Some(5),
        None,
    )
    .await
    .unwrap();
    assert!(page.hits.is_empty());
}

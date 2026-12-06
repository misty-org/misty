use std::sync::Arc;

use tauri::test::MockRuntime;
use tauri::Manager;

use super::*;
use crate::engines::plan_review::{self, PlanDecision, PlanReview, PlanStatus};
use crate::engines::support::event_sink::{Emit, EventSink};

struct Quiet;

impl Emit for Quiet {
    fn emit_json(&self, _: &str, _: &str) {}
}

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
        let folder = data.path().join("project");
        std::fs::create_dir_all(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        Self {
            app,
            _data: data,
            folder,
        }
    }

    fn webview(&self) -> tauri::Webview<MockRuntime> {
        self.app.get_webview("window-1").unwrap()
    }

    fn other(&self) -> tauri::Webview<MockRuntime> {
        self.app.get_webview("settings").unwrap()
    }

    fn db(&self) -> database::store::Store {
        self.app.state::<MistyRuntime>().environment.store()
    }

    fn folder(&self) -> String {
        self.folder.to_string_lossy().into_owned()
    }
}

#[test]
fn a_space_key_is_trimmed_bounded_and_defaults_to_personal() {
    assert_eq!(space_key("  ").unwrap(), "personal");
    assert_eq!(space_key(" team ").unwrap(), "team");
    assert!(space_key("a\nb").is_err());
    assert!(space_key(&"x".repeat(201)).is_err());
    assert_eq!(space_key(&"x".repeat(200)).unwrap().len(), 200);
}

#[tokio::test]
async fn only_a_profile_s_window_may_call_the_engine_commands() {
    let fixture = Fixture::new();
    let refused = "Only a profile's window can do this.";
    assert!(person_window(&fixture.webview()).is_ok());
    assert_eq!(person_window(&fixture.other()).unwrap_err(), refused);
    let state = fixture.app.state::<MistyRuntime>();
    assert_eq!(
        engine_chat_clear(fixture.other(), state.clone(), "a".into(), "c".into())
            .await
            .unwrap_err(),
        refused
    );
    assert_eq!(
        engine_models(fixture.other(), "claude".into())
            .await
            .err()
            .unwrap(),
        refused
    );
    assert_eq!(
        engine_settings_get(fixture.other()).await.err().unwrap(),
        refused
    );
}

#[tokio::test]
async fn commands_for_an_engine_with_no_adapter_are_refused() {
    let fixture = Fixture::new();
    let refused = "That engine has no adapter.";
    let state = || fixture.app.state::<MistyRuntime>();
    assert_eq!(
        engine_models(fixture.webview(), "nope".into())
            .await
            .err()
            .unwrap(),
        refused
    );
    assert_eq!(
        engine_catalog(
            fixture.webview(),
            state(),
            "a".into(),
            "nope".into(),
            fixture.folder()
        )
        .await
        .err()
        .unwrap(),
        refused
    );
    assert_eq!(
        engine_command_run(
            fixture.webview(),
            state(),
            "a".into(),
            "c".into(),
            "nope".into(),
            fixture.folder(),
            "/help".into(),
            String::new(),
        )
        .await
        .err()
        .unwrap(),
        refused
    );
    assert_eq!(
        engine_chat_resume(
            fixture.webview(),
            state(),
            "a".into(),
            "c".into(),
            "nope".into(),
            fixture.folder(),
            "s".into(),
        )
        .await
        .unwrap_err(),
        refused
    );
}

#[tokio::test]
async fn resuming_a_session_keeps_it_only_in_the_chats_branch_folder_and_clearing_forgets_it() {
    let fixture = Fixture::new();
    let db = fixture.db();
    let state = || fixture.app.state::<MistyRuntime>();
    let resume = |folder: String, session: &str| {
        engine_chat_resume(
            fixture.webview(),
            state(),
            "acct".into(),
            "chat".into(),
            "codex".into(),
            folder,
            session.into(),
        )
    };
    resume(fixture.folder(), "s-1").await.unwrap();
    assert_eq!(store::chat_session(&db, "acct", "chat"), None, "no branch");

    record_branch(&db, "chat", &fixture.folder());
    let gone = fixture.folder.join("gone").to_string_lossy().into_owned();
    resume(gone, "s-0").await.unwrap();
    assert_eq!(store::chat_session(&db, "acct", "chat"), None, "no folder");

    resume(fixture.folder(), "s-1").await.unwrap();
    assert_eq!(
        store::chat_session(&db, "acct", "chat"),
        Some(("codex".into(), "s-1".into()))
    );
    assert_eq!(
        store::session(&db, "acct", "chat", "codex", &fixture.folder()).as_deref(),
        Some("s-1")
    );
    assert_eq!(
        store::chat_session(&db, "other", "chat"),
        None,
        "kept for its account"
    );

    engine_chat_clear(fixture.webview(), state(), "acct".into(), "chat".into())
        .await
        .unwrap();
    assert_eq!(store::chat_session(&db, "acct", "chat"), None);
}

#[tokio::test]
async fn a_thread_shares_its_chats_branch_and_forks_natively_only_with_a_codex_session() {
    let fixture = Fixture::new();
    let db = fixture.db();
    let state = || fixture.app.state::<MistyRuntime>();
    let branch = |thread: &str| {
        thread_branch(
            fixture.webview(),
            state(),
            "acct".into(),
            "chat".into(),
            thread.into(),
            1,
        )
    };
    assert_eq!(
        branch("  ").await.err().unwrap(),
        "A thread needs a conversation of its own."
    );
    assert!(branch("chat").await.is_err());
    assert!(!branch("thread").await.unwrap().native, "no branch");
    assert!(crate::engines::chat_folder::current(&db, "acct", "thread").is_none());

    record_branch(&db, "chat", &fixture.folder());
    assert!(!branch("thread").await.unwrap().native, "no codex session");
    assert_eq!(
        crate::engines::chat_folder::current(&db, "acct", "thread"),
        Some(std::path::PathBuf::from(fixture.folder()))
    );
}

fn record_branch(db: &database::store::Store, conversation: &str, folder: &str) {
    db.connect()
        .unwrap()
        .execute(
            "INSERT INTO project_chat_branches (account, conversation, project_id, branch, mode, folder)
             VALUES ('acct', ?1, 'p1', 'acct/b1', 'direct', ?2)",
            [conversation, folder],
        )
        .unwrap();
}

#[tokio::test]
async fn answering_a_question_needs_a_live_turn() {
    let fixture = Fixture::new();
    let state = fixture.app.state::<EngineState>();
    assert_eq!(
        engine_answer_question(
            fixture.webview(),
            state,
            "commands-test-ended-run".into(),
            "q".into(),
            None,
        )
        .await
        .unwrap_err(),
        "That turn has ended."
    );
}

fn next_turn_review(plan_id: &str) -> PlanReview {
    PlanReview {
        plan_id: plan_id.into(),
        engine: "codex".into(),
        session_id: "s".into(),
        workspace_path: "/tmp/misty-commands-plan".into(),
        run_id: None,
        revision: 0,
        title: "Plan".into(),
        content: "do it".into(),
        content_hash: plan_review::content_hash("do it"),
        complete: true,
        review_kind: plan_review::PlanReviewKind::NextTurn,
        native_plan_id: None,
        exec_permission: "auto".into(),
        status: PlanStatus::AwaitingReview,
        execution: plan_review::PlanExecution::NotStarted,
        decision: None,
        decision_intent_at: None,
        applied_at: None,
        created_at: 0,
        updated_at: 0,
        superseded_by: None,
    }
}

#[tokio::test]
async fn a_next_turn_plan_is_settled_here_and_approval_continues_in_auto() {
    let fixture = Fixture::new();
    let db = Arc::clone(&fixture.app.state::<EngineState>().db);
    let respond = |plan: &str, revision: i64, decision: PlanDecision| {
        let feedback =
            (decision == PlanDecision::RequestChanges).then(|| "Smaller steps.".to_string());
        engine_plan_respond(
            fixture.webview(),
            fixture.app.state::<EngineState>(),
            plan.into(),
            revision,
            decision,
            feedback,
        )
    };
    assert_eq!(
        respond("missing", 1, PlanDecision::Approve)
            .await
            .err()
            .unwrap(),
        "That plan is gone."
    );

    let revision = plan_review::record_review(&db, &next_turn_review("approve-me")).unwrap();
    let decided = respond("approve-me", revision, PlanDecision::Approve)
        .await
        .unwrap();
    assert!(!decided.native);
    assert!(decided.continue_in_auto);
    assert_eq!(decided.review.status, PlanStatus::Approved);
    assert!(decided.review.applied_at.is_some());

    let again = respond("approve-me", revision, PlanDecision::RequestChanges)
        .await
        .unwrap();
    assert_eq!(
        again.review.status,
        PlanStatus::Approved,
        "a second answer finds it already settled"
    );
    assert!(!again.continue_in_auto);

    let revision = plan_review::record_review(&db, &next_turn_review("change-me")).unwrap();
    assert!(
        engine_plan_respond(
            fixture.webview(),
            fixture.app.state::<EngineState>(),
            "change-me".into(),
            revision,
            PlanDecision::RequestChanges,
            Some("  ".into()),
        )
        .await
        .is_err(),
        "asking for changes needs what to change"
    );
    let changed = respond("change-me", revision, PlanDecision::RequestChanges)
        .await
        .unwrap();
    assert!(!changed.continue_in_auto);
    assert_eq!(changed.review.status, PlanStatus::ChangesRequested);
}

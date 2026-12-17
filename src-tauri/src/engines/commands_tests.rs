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

    fn db(&self) -> storage::store::Store {
        self.app.state::<MistyRuntime>().environment.store()
    }

    fn folder(&self) -> String {
        self.folder.to_string_lossy().into_owned()
    }
}

#[test]
fn a_space_key_is_trimmed_bounded_and_never_empty() {
    assert!(space_key("  ").is_err());
    assert!(space_key("").is_err());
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
}

#[tokio::test]
async fn a_thread_starts_with_a_copy_of_its_chats_folder_and_forks_natively_only_with_a_codex_session(
) {
    let fixture = Fixture::new();
    let db = fixture.db();
    let state = || fixture.app.state::<MistyRuntime>();
    let start = |thread: &str| {
        thread_folder(
            fixture.webview(),
            state(),
            "acct".into(),
            "chat".into(),
            thread.into(),
            1,
        )
    };
    assert_eq!(
        start("  ").await.err().unwrap(),
        "A thread needs a conversation of its own."
    );
    assert!(start("chat").await.is_err());
    assert!(!start("empty").await.unwrap().native, "no chat folder");
    let empty = crate::engines::chat_folder::current(&db, "empty").unwrap();
    assert!(empty.join("outputs").is_dir());
    assert_eq!(std::fs::read_dir(empty.join("outputs")).unwrap().count(), 0);

    let chat = crate::engines::chat_folder::working_folder(&db, "chat").unwrap();
    std::fs::write(chat.join("outputs").join("notes.md"), "kept").unwrap();
    assert!(!start("thread").await.unwrap().native, "no codex session");
    let thread = crate::engines::chat_folder::current(&db, "thread").unwrap();
    assert_ne!(thread, chat);
    assert_eq!(
        std::fs::read_to_string(thread.join("outputs").join("notes.md")).unwrap(),
        "kept"
    );
    std::fs::write(chat.join("outputs").join("notes.md"), "changed").unwrap();
    assert!(!start("thread").await.unwrap().native);
    assert_eq!(
        std::fs::read_to_string(thread.join("outputs").join("notes.md")).unwrap(),
        "kept",
        "a thread's folder is made once"
    );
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
    let respond = |plan: &str, revision: Option<i64>, decision: PlanDecision| {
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
        respond("missing", None, PlanDecision::Approve)
            .await
            .err()
            .unwrap(),
        "That plan is gone."
    );

    let revision = plan_review::record_review(&db, &next_turn_review("approve-me")).unwrap();
    let decided = respond("approve-me", None, PlanDecision::Approve)
        .await
        .unwrap();
    assert!(!decided.native);
    assert!(decided.continue_in_auto);
    assert_eq!(decided.review.status, PlanStatus::Approved);
    assert!(decided.review.applied_at.is_some());

    let again = respond("approve-me", Some(revision), PlanDecision::RequestChanges)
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
            Some(revision),
            PlanDecision::RequestChanges,
            Some("  ".into()),
        )
        .await
        .is_err(),
        "asking for changes needs what to change"
    );
    let changed = respond("change-me", Some(revision), PlanDecision::RequestChanges)
        .await
        .unwrap();
    assert!(!changed.continue_in_auto);
    assert_eq!(changed.review.status, PlanStatus::ChangesRequested);
}

#[test]
fn an_answer_relayed_from_another_member_names_them() {
    assert_eq!(super::answerer(Some("4f1c-ana_2")), Some("4f1c-ana_2"));
    assert_eq!(super::answerer(Some("  ben  ")), Some("ben"));
    assert_eq!(super::answerer(None), None);
    assert_eq!(super::answerer(Some("")), None);
    assert_eq!(super::answerer(Some("ana; drop")), None);
    assert_eq!(super::answerer(Some(&"a".repeat(129))), None);
}

#[tokio::test]
async fn skills_manager_requires_a_person_window_and_an_existing_grant() {
    use crate::engines::skills_secrets::skills_discover;
    let fixture = Fixture::new();
    let state = || fixture.app.state::<MistyRuntime>();
    assert!(
        skills_discover(fixture.other(), state(), None, Some("codex".into()))
            .await
            .is_err()
    );
    assert!(
        skills_discover(fixture.webview(), state(), None, Some("unknown".into()))
            .await
            .is_err()
    );
    assert!(skills_discover(
        fixture.webview(),
        state(),
        Some(fixture.folder()),
        Some("codex".into())
    )
    .await
    .is_err());
}

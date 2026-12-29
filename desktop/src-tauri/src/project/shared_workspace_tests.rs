use super::*;
use crate::sessions::conversations;

fn workspace() -> SharedWorkspace {
    serde_json::from_value(json!({
        "id": "ws-1", "space_id": "space-1", "name": "Shop", "repo_url": "https://github.com/team/shop.git",
        "base_branch": "trunk", "branch": "misty/shared/shop", "setup": [{ "argv": ["pnpm", "install"] }],
        "setup_version": 4, "engine_id": "claude", "members": [],
    }))
    .unwrap()
}

#[test]
fn a_computer_without_the_project_shows_the_steps_and_nothing_to_approve() {
    let session = tempfile::tempdir().unwrap();
    let place = Place::of(session.path(), "ws-1");
    let here = serde_json::to_value(look(&place, &workspace())).unwrap();
    assert_eq!(
        here,
        json!({
            "workspaceId": "ws-1",
            "folder": null,
            "project": { "ready": false, "problem": null },
            "setup": {
                "ready": false, "version": 4, "steps": [{ "argv": ["pnpm", "install"], "done": false }],
                "reviewFiles": [], "changedFiles": [], "changed": false, "running": false, "fingerprint": "",
            },
        })
    );
}

#[test]
fn one_setup_of_a_workspace_runs_at_a_time_and_can_be_stopped() {
    let first = Setup::start("ws-one-at-a-time").unwrap();
    assert!(Setup::runs("ws-one-at-a-time"));
    assert!(Setup::start("ws-one-at-a-time").is_err());
    assert!(!*first.stop.borrow());
    Setup::stop("ws-one-at-a-time");
    assert!(*first.stop.borrow());
    drop(first);
    assert!(!Setup::runs("ws-one-at-a-time"));
    // Nothing runs, so there is nothing to stop.
    Setup::stop("ws-one-at-a-time");
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_step_ends_the_setup_and_going_on_starts_with_it() {
    let session = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let place = Place::of(session.path(), "ws-1");
    let mut workspace = workspace();
    workspace.setup = serde_json::from_value(json!([
        { "argv": ["echo", "one"] }, { "argv": ["ls", "-d", "made/later"] }, { "argv": ["echo", "three"] },
    ]))
    .unwrap();
    let env = vec![("PATH".to_owned(), "/usr/bin:/bin".to_owned())];
    let told = Mutex::new(Vec::new());
    let run = || async {
        let shown = setup::look(&place, root.path(), &workspace);
        setup::approve(&place, root.path(), &workspace, &shown.fingerprint).unwrap();
        let (_send, stop) = watch::channel(false);
        run_steps(
            &place,
            root.path(),
            &workspace,
            env.clone(),
            stop,
            |progress| {
                told.lock().unwrap().push(progress);
            },
        )
        .await;
        std::mem::take(&mut *told.lock().unwrap())
    };
    let first = run().await;
    let ends: Vec<_> = first
        .iter()
        .filter(|progress| progress.line.is_none())
        .map(|progress| (progress.step, progress.state))
        .collect();
    assert_eq!(
        ends,
        [
            (0, StepState::Running),
            (0, StepState::Done),
            (1, StepState::Running),
            (1, StepState::Failed),
        ]
    );
    assert!(first
        .iter()
        .any(|progress| progress.line.as_deref() == Some("one")));
    assert!(first
        .last()
        .unwrap()
        .exit_code
        .is_some_and(|code| code != 0));
    std::fs::create_dir_all(root.path().join("made/later")).unwrap();
    let steps: Vec<_> = run().await.iter().map(|progress| progress.step).collect();
    assert_eq!((steps.first(), steps.last()), (Some(&1), Some(&2)));
    assert!(setup::look(&place, root.path(), &workspace).ready);
}

#[test]
fn says_what_is_wrong_with_the_agent() {
    let found = |installed, auth_state| HostProviderStatus {
        id: "claude".into(),
        installed,
        version: installed.then(|| "2.1.0".into()),
        auth_state,
        checked_at_ms: 1,
        setup_hint: Some("Run `claude`".into()),
    };
    let state = |found| agent_state("claude", Some(EngineKind::Claude), found);
    let ready = state(Some(found(true, AuthState::SignedIn)));
    assert!(ready.ready && ready.signed_in && ready.setup_hint.is_none());
    // Some agents can't say whether they are signed in. The first turn shows it.
    assert!(state(Some(found(true, AuthState::Unknown))).ready);
    let signed_out = state(Some(found(true, AuthState::Expired)));
    assert!(!signed_out.ready && signed_out.installed && !signed_out.signed_in);
    assert!(signed_out.problem.unwrap().contains("signed in"));
    assert_eq!(signed_out.setup_hint.as_deref(), Some("Run `claude`"));
    let missing = state(Some(found(false, AuthState::SignedOut)));
    assert!(missing.problem.unwrap().contains("installed"));
    assert!(!state(None).ready);
    assert!(!agent_state("newer", None, None).ready);
    let hermes = HostProviderStatus {
        id: "hermes".into(),
        ..found(true, AuthState::SignedIn)
    };
    assert!(!agent_state("hermes", Some(EngineKind::HERMES), Some(hermes)).ready);
}

#[test]
fn always_allow_counts_for_this_turn_only() {
    let claude = Some(EngineKind::Claude);
    assert_eq!(
        answer_for(claude, Some(ApprovalDecision::AllowAlways), None),
        RequestAnswer::Approval(ApprovalDecision::AllowThread)
    );
    assert_eq!(
        answer_for(
            claude,
            Some(ApprovalDecision::Deny),
            Some(json!({ "a": "b" }))
        ),
        RequestAnswer::Approval(ApprovalDecision::Deny)
    );
    assert_eq!(
        answer_for(claude, None, Some(json!({ "Which?": "This" }))),
        RequestAnswer::Input(json!({ "Which?": "This" }))
    );
    assert_eq!(
        answer_for(claude, None, None),
        RequestAnswer::Input(json!({}))
    );
    assert_eq!(
        answer_for(Some(EngineKind::Codex), None, None),
        RequestAnswer::Approval(ApprovalDecision::Deny)
    );
}

#[test]
fn owner_scoped_turn_account_matches_plain_signed_in_account() {
    let info = |session: &str, account: &str| misty_core::protocol::EngineInfo {
        session: session.into(),
        run_id: "run-1".into(),
        account: account.into(),
        engine: "claude".into(),
        folder: None,
        open_turn: Some("turn-1".into()),
        native_session: None,
        seq: 1,
        turn_from: 0,
        request: None,
        waiting: Vec::new(),
    };
    let session = turn_session("turn-1");
    let matched = matching_open_turn(
        vec![
            info("other-session", "owner:user-1:device-1"),
            info(&session, "owner:user-2:device-9"),
            info(&session, "owner:user-1:device-1"),
        ],
        &session,
        "user-1",
    )
    .expect("owner:<uid>:<did> should match plain <uid>");
    assert_eq!(matched.account, "owner:user-1:device-1");

    // Plain account and owner:<uid> without device suffix also match.
    assert!(matching_open_turn(vec![info(&session, "user-1")], &session, "user-1").is_some());
    assert!(matching_open_turn(vec![info(&session, "owner:user-1")], &session, "user-1").is_some());

    // Another user or empty account never matches.
    assert!(matching_open_turn(
        vec![info(&session, "owner:user-2:device-1")],
        &session,
        "user-1"
    )
    .is_none());
    assert!(
        matching_open_turn(vec![info(&session, "owner:user-1:device-1")], &session, "").is_none()
    );
    assert!(matching_open_turn(vec![info(&session, "")], &session, "user-1").is_none());
}

#[test]
fn a_shared_chat_leaves_this_computers_ids_and_paths_behind() {
    let document = json!({
        "run": { "id": "run-private", "session_id": "account\nchat\nrun", "prompt": "Fix /Users/sam/shop/a.ts",
            "created_at": "2026-12-01T10:00:00Z" },
        "events": [{ "payload": { "result": "see /Users/sam/secret/notes.txt" } }], "status": "completed",
    })
    .to_string();
    let turn = shared_turn(1_764_583_200_000, &document, "/Users/sam/shop").unwrap();
    assert_eq!(turn.text, "Fix ./a.ts");
    assert_eq!(turn.document["run"]["id"], json!(turn.id));
    assert_eq!(turn.created_at, "2025-12-01T10:00:00.000Z");
    let all = turn.document.to_string();
    assert!(
        !all.contains("run-private") && !all.contains("account") && !all.contains("/Users/sam")
    );
    assert!(shared_turn(0, "{}", "").is_none());
    assert!(shared_turn(0, r#"{"run":{"prompt":"  "},"events":[]}"#, "").is_none());
}

#[test]
fn exports_a_whole_chat_in_order_with_new_ids() {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::at(directory.path().join("misty.db"));
    assert!(export(&store, "me", "c1").is_err());
    let db = store.connect().unwrap();
    db.execute(
        "INSERT INTO conversations (account, id, workspace_id, engine_id, title, folder) VALUES ('me', 'c1', 'w', 'claude', 'Fix tests', '')",
        [],
    )
    .unwrap();
    for (id, state, at) in [
        ("b", "completed", 2),
        ("a", "failed", 1),
        ("c", "running", 3),
    ] {
        db.execute(
            "INSERT INTO conversation_turns (account, conversation, id, state, started_at, document) VALUES ('me', 'c1', ?1, ?2, ?3, ?4)",
            rusqlite::params![id, state, at, json!({ "run": { "prompt": id }, "events": [] }).to_string()],
        )
        .unwrap();
    }
    let first = export(&store, "me", "c1").unwrap();
    let texts: Vec<_> = first.turns.iter().map(|turn| turn.text.as_str()).collect();
    assert_eq!((first.title.as_str(), texts), ("Fix tests", vec!["a", "b"]));
    let again = export(&store, "me", "c1").unwrap();
    assert!(first.id != again.id && first.turns[0].id != again.turns[0].id);
    assert!(export(&store, "someone-else", "c1").is_err());
    assert!(conversations::whole(&store, "me", "c2").unwrap().is_none());
}

#[test]
fn work_nobody_else_has_is_never_deleted() {
    let session = tempfile::tempdir().unwrap();
    let place = Place::of(session.path(), "ws-1");
    std::fs::create_dir_all(place.dir().join("shop")).unwrap();
    std::fs::write(
        place.file("about.json"),
        json!({ "id": "ws-1", "space_id": "space-1", "folder": "shop" }).to_string(),
    )
    .unwrap();
    // It isn't a project Git can read, so nobody can say that everything in it was sent.
    let left = leave(&place, true).unwrap();
    assert!(!left.deleted && left.problem.is_some());
    assert!(place.dir().join("shop").is_dir());
    let left = leave(&place, false).unwrap();
    assert_eq!(
        left,
        SharedWorkspaceLeft {
            deleted: false,
            problem: None
        }
    );
}

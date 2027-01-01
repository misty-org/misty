use axum::routing::get;
use axum::Router;

use super::*;
use crate::host::remote::remote_control::tests::device_fixture;
use crate::host::runs::run_family::given_to;
use crate::permits::StartedBy;

/// What the server answers about a run that may do `given`.
fn answer(given: &Value) -> Value {
    json!({ "given": given, "own": [{ "page": "my_work", "revision": 0, "rules": {} }], "spaces": [] })
}

fn given(mode: Mode, spaces: &[&str]) -> Value {
    let spaces: Vec<String> = spaces.iter().map(|id| (*id).to_owned()).collect();
    json!(given_to(mode, &spaces, StartedBy::Person))
}

/// The owner takes something back from a chat that works. Its next step stays on this computer and never reaches the
/// server, and is still held to it.
#[test]
fn a_run_narrowed_midway_is_held_to_it_on_its_next_step_here() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let says = Arc::new(Mutex::new(answer(&given(Mode::Full, &[]))));
    let origin = runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let told = Arc::clone(&says);
        let app = Router::new().route(
            "/me/runs/permit",
            get(move || {
                let body = lock(&told).to_string();
                async move { ([("content-type", "application/json")], body) }
            }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        origin
    });
    let (remote, _, _) = device_fixture(dir.path(), &runtime, &origin, "owner");
    let server = &remote.mcp_server;
    server.register_run(HostMcpRun {
        run_token: "tok".into(),
        job_id: "run_1".into(),
        bot_id: String::new(),
        session_id: "c1".into(),
        provider: "claude".into(),
        caller: CallerKind::OrdinaryChat,
        mode: PermissionMode::Bypass,
        card: BotCardScope::default(),
        daily_minutes_limit: 0,
        daily_usd_limit_cents: 0,
        run_pass_token: "mrp_test".into(),
        api_base: Some(origin),
        active_job: None,
        allowed_tools: None,
        script_is_approved: false,
        origin_kind: "user".into(),
        parent_job_id: String::new(),
        family_id: "run_1".into(),
        depth: 0,
        inside_ask_turn: false,
    });
    let permits = remote.permits();
    let trust = server.trust.as_ref().unwrap();
    let first = permits.read(trust, &lock(&says), permits.changes_so_far());
    server.carry_permit("tok", first.map(Arc::new));

    let step = |tool: &str| {
        let mut arguments = json!({ "path": "notes.txt" });
        if tool == "files.write" {
            arguments["content"] = json!("x");
        }
        runtime.block_on(server.check_local_action("tok", tool, &arguments, None))
    };
    let held = || {
        let run = server.active_runs().remove(0);
        (run.mode, run.card.allowed_spaces)
    };
    let now_says = |body: Value| {
        *lock(&says) = body;
        permits.changed(None);
    };
    assert!(step("files.write").allowed);
    assert_eq!(held(), (PermissionMode::Bypass, vec![]));

    now_says(answer(&given(Mode::Edits, &["sp_1", "sp_2"])));
    let read = step("files.read");
    assert!(read.allowed, "{}", read.result);
    let less = (
        PermissionMode::ApprovedAhead,
        vec!["sp_1".to_owned(), "sp_2".to_owned()],
    );
    assert_eq!(held(), less);

    // Nothing that is missing, can't be read or says more gives anything back.
    for body in [
        Value::Null,
        answer(&Value::Null),
        answer(&json!({ "mode": "anything" })),
        answer(&given(Mode::Full, &[])),
    ] {
        now_says(body.clone());
        step("files.read");
        assert_eq!(held(), less, "{body}");
    }

    now_says(answer(&given(Mode::Plan, &["sp_2", "sp_3"])));
    let refused = step("files.write");
    assert!(!refused.allowed, "{}", refused.result);
    assert!(refused.result.to_string().contains("Plan mode"));
    assert!(step("files.read").allowed);
    assert_eq!(held(), (PermissionMode::Ask, vec!["sp_2".to_owned()]));
    now_says(answer(&given(Mode::Full, &[])));
    assert!(!step("files.write").allowed);
}

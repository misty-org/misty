use std::path::PathBuf;

use serde_json::json;

use super::*;

type Heard = Arc<Mutex<Vec<(&'static str, Value)>>>;

fn shape(message: &ClientMessage) -> (&'static str, Value) {
    let json = |text: &str| serde_json::from_str(text).unwrap();
    match message {
        ClientMessage::AgentRunStart { run } => ("start", json(run)),
        ClientMessage::AgentRunCheck { call } => ("check", json(call)),
        ClientMessage::AgentRunEnd { ended } => ("end", json(ended)),
        other => panic!("an agent's run never sends {other:?}"),
    }
}

/// A background program that answers as `answer` does, and what it was sent.
fn program(
    answer: impl Fn(&str, &Value) -> Result<Reply, Lost> + Send + Sync + 'static,
) -> (Runs, Heard) {
    let heard = Heard::default();
    let kept = heard.clone();
    let runs = Runs::over(
        Arc::new(move |message, _| {
            let (kind, body) = shape(&message);
            let reply = answer(kind, &body);
            kept.lock().unwrap().push((kind, body));
            Box::pin(async move { reply })
        }),
        Arc::new(|| Some("ana".to_owned())),
    );
    (runs, heard)
}

fn told(value: Value) -> Result<Reply, Lost> {
    Ok(Reply::Json(value.to_string()))
}

fn ready(kind: &str, _: &Value) -> Result<Reply, Lost> {
    match kind {
        "start" => told(json!({ "ready": true, "why": "" })),
        "end" => Ok(Reply::Done),
        _ => told(json!({
            "allowed": true,
            "approved": false,
            "reads": { "private": true, "outside": false, "sources": ["Tasks in Design"] },
        })),
    }
}

fn run(run_id: &str, parent: &str) -> AgentRun {
    AgentRun {
        run_id: run_id.to_owned(),
        account: "ana".to_owned(),
        session_id: "chat-1".to_owned(),
        parent_run_id: parent.to_owned(),
        ..AgentRun::default()
    }
}

fn update(run_id: &str) -> AgentCall {
    AgentCall {
        run_id: run_id.to_owned(),
        call_id: "call-1".to_owned(),
        action: "teams.task_update".to_owned(),
        arguments: json!({ "spaceId": "another-space", "taskId": "task-1", "title": "New" }),
        read_outside: vec!["example.com".to_owned()],
    }
}

fn kinds(heard: &Heard) -> Vec<&'static str> {
    heard
        .lock()
        .unwrap()
        .iter()
        .map(|(kind, _)| *kind)
        .collect()
}

#[tokio::test]
async fn a_step_the_app_does_itself_is_checked_with_the_run_it_belongs_to() {
    let (runs, heard) = program(ready);
    runs.begin(run("run-1", ""));

    let answer = runs.check(update("run-1")).await.unwrap();

    assert!(answer.allowed);
    assert_eq!(answer.reads.sources, ["Tasks in Design"]);
    assert_eq!(kinds(&heard), ["start", "check"]);
    let heard = heard.lock().unwrap();
    assert_eq!(heard[0].1["session_id"], "chat-1");
    assert_eq!(heard[0].1["space_ids"], json!([]));
    assert_eq!(heard[1].1["action"], "teams.task_update");
    assert_eq!(heard[1].1["arguments"]["spaceId"], "another-space");
    assert_eq!(heard[1].1["read_outside"], json!(["example.com"]));
}

#[tokio::test(start_paused = true)]
async fn a_run_without_space_tools_says_why_and_asks_again_later() {
    let (runs, heard) = program(|kind, body| match kind {
        "start" => told(json!({ "ready": false, "why": "You're offline." })),
        _ => ready(kind, body),
    });
    runs.begin(run("run-1", ""));

    let why = Missed::NotReady("You're offline.".to_owned());
    assert_eq!(runs.check(update("run-1")).await, Err(why.clone()));
    assert_eq!(runs.check(update("run-1")).await, Err(why.clone()));
    assert_eq!(kinds(&heard), ["start"]);

    tokio::time::advance(TRY_AGAIN).await;
    assert_eq!(runs.check(update("run-1")).await, Err(why));
    assert_eq!(kinds(&heard), ["start", "start"]);
}

#[tokio::test]
async fn an_older_background_program_leaves_the_local_tools_alone() {
    let (runs, _) =
        program(|_, _| Err(Lost::Host(HostError::Unsupported("agent_run.start".into()))));
    runs.begin(run("run-1", ""));
    assert_eq!(
        runs.check(update("run-1")).await,
        Err(Missed::NotReady(OLD_HOST.to_owned()))
    );
}

#[tokio::test]
async fn another_accounts_run_is_never_registered() {
    let (runs, heard) = program(ready);
    runs.begin(AgentRun {
        account: "bo".to_owned(),
        ..run("run-1", "")
    });
    assert_eq!(
        runs.check(update("run-1")).await,
        Err(Missed::NotReady(SIGNED_OUT.to_owned()))
    );
    assert!(kinds(&heard).is_empty());
}

#[tokio::test]
async fn a_run_started_by_an_agent_is_registered_after_its_parent() {
    let (runs, heard) = program(ready);
    runs.begin(run("child", "parent"));
    runs.begin(run("parent", ""));

    runs.settle("child", 0).await.unwrap();

    let heard = heard.lock().unwrap();
    let starts: Vec<&Value> = heard
        .iter()
        .filter(|(kind, _)| *kind == "start")
        .map(|(_, body)| body)
        .collect();
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0]["run_id"], "parent");
    assert_eq!(starts[1]["run_id"], "child");
    assert_eq!(starts[1]["parent_run_id"], "parent");
}

#[tokio::test]
async fn a_restarted_background_program_learns_the_run_again() {
    let restarted = AtomicBool::new(true);
    let (runs, heard) = program(move |kind, body| {
        if kind == "check" && restarted.swap(false, Ordering::SeqCst) {
            return Err(Lost::Host(HostError::NotFound("run-1".into())));
        }
        ready(kind, body)
    });
    runs.begin(run("run-1", ""));

    assert!(runs.check(update("run-1")).await.is_ok());
    assert_eq!(kinds(&heard), ["start", "check", "start", "check"]);
}

#[tokio::test]
async fn a_call_that_gets_no_answer_is_never_taken_for_one_that_wasnt_sent() {
    let (runs, _) = program(|kind, body| match kind {
        "check" => Err(Lost::Host(HostError::Timeout)),
        _ => ready(kind, body),
    });
    runs.begin(run("run-1", ""));
    let unknown = Err(Missed::Unanswered(NO_ANSWER.to_owned()));
    assert_eq!(runs.check(update("run-1")).await, unknown);
}

fn ended(run_id: &str, state: &str, seconds_used: u64, cents_used: i64) -> AgentRunEnded {
    AgentRunEnded {
        run_id: run_id.to_owned(),
        state: state.to_owned(),
        seconds_used,
        cents_used,
    }
}

#[tokio::test]
async fn a_run_ends_once_with_all_it_used() {
    let (runs, heard) = program(ready);
    runs.begin(run("run-1", ""));
    runs.settle("run-1", 0).await.unwrap();

    runs.used(ended("run-1", "done", 40, 12)).await;
    assert!(runs.slot("run-1").is_some());

    runs.slot("run-1")
        .unwrap()
        .over
        .store(true, Ordering::SeqCst);
    runs.used(ended("run-1", "stopped", 2, 3)).await;
    runs.used(ended("run-1", "done", 0, 0)).await;

    assert!(runs.slot("run-1").is_none());
    assert_eq!(kinds(&heard), ["start", "end"]);
    assert_eq!(
        heard.lock().unwrap()[1].1,
        json!({ "run_id": "run-1", "state": "stopped", "seconds_used": 42, "cents_used": 15 })
    );
    assert_eq!(
        runs.check(update("run-1")).await,
        Err(Missed::NotReady(NO_RUN.to_owned()))
    );
}

#[tokio::test]
async fn a_run_that_goes_on_before_it_ended_stays_registered() {
    let (runs, heard) = program(ready);
    runs.begin(run("run-1", ""));
    runs.settle("run-1", 0).await.unwrap();
    runs.slot("run-1")
        .unwrap()
        .over
        .store(true, Ordering::SeqCst);

    runs.begin(run("run-1", ""));
    runs.used(ended("run-1", "done", 5, 0)).await;

    assert_eq!(kinds(&heard), ["start"]);
    assert!(runs.is_open("run-1"));
}

#[test]
fn a_run_is_described_the_way_its_screen_knows_it() {
    let body = json!({
        "account": "ana",
        "conversation_id": "chat-1",
        "prompt": "\n  Fix the header, api_key=abc123\nand more",
        "parent_run_id": "invocation_parent",
        "engine": { "id": "claude", "model": "opus", "effort": "high" },
    });
    let facts = RunFacts::of_request("invocation_1", &body);
    let described = run_of(
        &facts,
        &body,
        Some(PathBuf::from("/work/site")),
        "Be short.".into(),
    );
    assert_eq!(described.run_id, "invocation_1");
    assert_eq!(described.session_id, "chat-1");
    assert_eq!(described.title, "Fix the header, ***");
    assert_eq!(described.engine, "claude");
    assert_eq!(described.mode, "approved_ahead");
    assert_eq!(described.folder, Some(PathBuf::from("/work/site")));
    assert_eq!(described.parent_run_id, "invocation_parent");
    assert!(described.space_ids.is_empty());
    assert_eq!(described.model, "opus");
    assert_eq!(described.effort, "high");
    assert_eq!(described.instructions, "Be short.");
    assert!(!described.buddy);

    let mode = |facts: RunFacts| run_of(&facts, &body, None, String::new()).mode;
    let ask = RunFacts {
        accepts_edits: false,
        ..facts.clone()
    };
    let edits = RunFacts {
        accepts_edits: true,
        ..ask.clone()
    };
    let bypass = RunFacts {
        bypass: true,
        ..edits.clone()
    };
    let plans = RunFacts {
        planning: true,
        ..facts
    };
    assert_eq!(mode(ask), "ask");
    assert_eq!(mode(edits), "approved_ahead");
    assert_eq!(mode(bypass), "bypass");
    assert_eq!(mode(plans), "ask");
}

#[test]
fn only_buddy_s_own_run_is_marked_as_buddy_s() {
    let marked = |body: Value| {
        let facts = RunFacts::of_request("invocation_1", &body);
        run_of(&facts, &body, None, String::new()).buddy
    };
    let mut body = json!({ "account": "ana", "prompt": "Hi", "engine": { "id": "claude" } });
    assert!(!marked(body.clone()));
    body["buddy"] = json!("yes");
    assert!(!marked(body.clone()));
    body["buddy"] = json!(true);
    assert!(marked(body));
}

#[test]
fn buddy_s_run_belongs_to_the_person_who_is_signed_in() {
    let mut body = json!({ "account": "desktop-copilot", "engine": { "id": "claude" } });
    let of = |body: &Value| facts_of("copilot-1", body, || Some("ana".into())).account;
    assert_eq!(of(&body), "desktop-copilot");
    body["buddy"] = json!(true);
    assert_eq!(of(&body), "ana");
    assert_eq!(facts_of("copilot-1", &body, || None).account, "");
}

#[tokio::test]
async fn stopping_a_run_signals_host_even_when_parked_unsettled_or_untracked() {
    let (runs, heard) = program(ready);

    // 1. Parked run (turn finished with goes_on = true) sends stopped with accumulated usage, once.
    runs.begin(run("parked", ""));
    runs.settle("parked", 0).await.unwrap();
    runs.used(ended("parked", "done", 15, 4)).await;
    assert!(runs.is_open("parked"));
    let plan = runs.plan_end("parked", true).unwrap();
    runs.run_end(plan).await;
    assert!(runs.plan_end("parked", true).is_none());
    assert!(runs.slot("parked").is_none());

    // 2. Unsettled run (ready == false) still sends stopped so host cancels any run family.
    runs.begin(run("unsettled", ""));
    let plan = runs.plan_end("unsettled", true).unwrap();
    runs.run_end(plan).await;
    assert!(runs.slot("unsettled").is_none());

    // 3. Untracked run (e.g. adopted after restart) still sends stopped when signed in, once.
    let plan = runs.plan_end("adopted-run", true).unwrap();
    runs.run_end(plan).await;
    assert!(runs.plan_end("adopted-run", true).is_none());

    // 4. Normal non-stop end on untracked run sends nothing.
    assert!(runs.plan_end("never-started", false).is_none());

    let ends: Vec<Value> = heard
        .lock()
        .unwrap()
        .iter()
        .filter(|(kind, _)| *kind == "end")
        .map(|(_, body)| body.clone())
        .collect();
    assert_eq!(
        ends,
        vec![
            json!({ "run_id": "parked", "state": "stopped", "seconds_used": 15, "cents_used": 4 }),
            json!({ "run_id": "unsettled", "state": "stopped", "seconds_used": 0, "cents_used": 0 }),
            json!({ "run_id": "adopted-run", "state": "stopped", "seconds_used": 0, "cents_used": 0 }),
        ]
    );

    // 5. When signed out, untracked stop sends nothing.
    let signed_out_heard = Heard::default();
    let kept = signed_out_heard.clone();
    let signed_out = Runs::over(
        Arc::new(move |message, _| {
            let (kind, body) = shape(&message);
            kept.lock().unwrap().push((kind, body));
            Box::pin(async { Ok(Reply::Done) })
        }),
        Arc::new(|| None),
    );
    assert!(signed_out.plan_end("adopted-run", true).is_none());
    assert!(kinds(&signed_out_heard).is_empty());
}

#[tokio::test]
async fn mcp_servers_returns_host_url_and_bearer_token() {
    let (runs, _) = program(|kind, body| match kind {
        "start" => told(json!({
            "ready": true,
            "why": "",
            "mcp_port": 47601,
            "mcp_token": "hmcp_test_1234567890",
        })),
        _ => ready(kind, body),
    });
    runs.begin(run("run-mcp", ""));
    let servers = runs.mcp_servers("run-mcp").await.unwrap();
    assert_eq!(servers["misty"]["type"], "http");
    assert_eq!(servers["misty"]["url"], "http://127.0.0.1:47601/mcp");
    assert_eq!(
        servers["misty"]["headers"]["Authorization"],
        "Bearer hmcp_test_1234567890"
    );

    let (offline, _) = program(|kind, body| match kind {
        "start" => told(json!({ "ready": false, "why": "offline" })),
        _ => ready(kind, body),
    });
    offline.begin(run("run-off", ""));
    assert!(offline.mcp_servers("run-off").await.is_none());
}

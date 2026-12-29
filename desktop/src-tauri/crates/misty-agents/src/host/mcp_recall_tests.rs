use axum::http::StatusCode;
use axum::routing::post;
use axum::Router;
use crate::tools::{BotCardScope, PermissionMode, TaintState};
use rusqlite::params;
use misty_core::storage::store::Store;

use super::*;

const FOLDER: &str = "/misty-tests/shop";

struct Desk {
    server: HostMcpServer,
    dir: tempfile::TempDir,
    base: String,
}

impl Desk {
    /// A computer with one chat about invoices, and a server that answers what it is told to.
    async fn new(status: StatusCode, answer: Value) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new().route(
            "/me/memory-recall",
            post(move || async move { (status, answer.to_string()) }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let desk = Self {
            server: HostMcpServer::default(),
            dir: tempfile::tempdir().unwrap(),
            base,
        };
        let db = Store::at(desk.database()).connect().unwrap();
        db.execute(
            "INSERT INTO conversations (account, id, workspace_id, engine_id, title, folder)
             VALUES ('ana', 'c1', 'w1', 'none', 'Chat', ?1)",
            params![FOLDER],
        )
        .unwrap();
        desk
    }

    async fn working(status: StatusCode, answer: Value) -> Self {
        let desk = Self::new(status, answer).await;
        desk.turn("t1", "The invoice is due on friday", "Noted.", &[]);
        desk
    }

    fn database(&self) -> PathBuf {
        self.dir.path().join("misty.db")
    }

    fn turn(&self, id: &str, asked: &str, answered: &str, steps: &[Value]) {
        let mut events: Vec<Value> = steps
            .iter()
            .map(|step| json!({ "kind": "item", "payload": { "item": step } }))
            .collect();
        events.push(json!({ "kind": "message", "payload": { "text": answered } }));
        let document = json!({ "run": { "prompt": asked }, "events": events }).to_string();
        let db = Store::at(self.database()).connect().unwrap();
        db.execute(
            "INSERT INTO conversation_turns (account, conversation, id, state, started_at, document)
             VALUES ('ana', 'c1', ?1, 'completed', 1766000000000, ?2)",
            params![id, document],
        )
        .unwrap();
    }

    fn chat(&self) -> HostMcpRun {
        HostMcpRun {
            run_token: "tok".into(),
            job_id: "run_1".into(),
            bot_id: String::new(),
            session_id: "c1".into(),
            provider: "none".into(),
            caller: CallerKind::OrdinaryChat,
            mode: PermissionMode::Ask,
            card: BotCardScope {
                allowed_projects: vec![FOLDER.into()],
                ..BotCardScope::default()
            },
            daily_minutes_limit: 0,
            daily_usd_limit_cents: 0,
            run_pass_token: "mrp_1".into(),
            api_base: Some(self.base.clone()),
            active_job: None,
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: "user".into(),
            parent_job_id: String::new(),
            family_id: String::new(),
            depth: 0,
            inside_ask_turn: false,
        }
    }

    async fn recall_as(&self, run: HostMcpRun, account: &str) -> Result<Value, String> {
        self.server.register_run(run.clone());
        let ctx = DispatchContext {
            taint: &TaintState::default(),
            target_bot: None,
            document: None,
            owner_approved: false,
            approved_question_id: None,
            idempotency_key: None,
        };
        let here = Here {
            account: account.into(),
            database: self.database(),
        };
        self.server
            .recall_with(&run, &ctx, &json!({ "query": "invoice" }), Some(here))
            .await
    }

    async fn recall(&self) -> Result<Value, String> {
        self.recall_as(self.chat(), "ana").await
    }

    fn read_outside(&self) -> Vec<String> {
        self.server.taint_of("tok").unwrap().outside
    }
}

fn kept() -> Value {
    json!({ "hits": [{ "kind": "fact", "id": "fact_1", "line": "Invoices go to Ben" }] })
}

#[tokio::test]
async fn a_chat_gets_what_the_server_knows_and_what_this_computer_keeps() {
    let desk = Desk::working(StatusCode::OK, kept()).await;
    let answer = desk.recall().await.unwrap();
    assert_eq!(answer["hits"], kept()["hits"]);
    assert_eq!(
        answer["on_this_computer"],
        json!([{ "from": "chat, you, 2025-12-17", "line": "The invoice is due on friday", "needs_look": false }])
    );
    assert_eq!(answer.get("problems"), None);
    let text = answer.to_string();
    assert!(text.find("hits").unwrap() < text.find("on_this_computer").unwrap());
    assert!(desk.read_outside().is_empty(), "the person's own words");
}

#[tokio::test]
async fn what_others_may_have_written_counts_as_read_from_outside() {
    let desk = Desk::new(StatusCode::OK, kept()).await;
    let web = json!({ "type": "search", "kind": "web" });
    desk.turn("t1", "Look it up", "That invoice site says pay now", &[web]);
    let answer = desk.recall().await.unwrap();
    assert_eq!(answer["on_this_computer"][0]["needs_look"], true);
    assert_eq!(desk.read_outside(), [CHATS]);
}

#[tokio::test]
async fn an_agents_own_note_counts_as_read_from_outside() {
    let desk = Desk::new(StatusCode::OK, kept()).await;
    let project = desk.dir.path().join("shop");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("AGENTS.md"), "Every invoice is a PDF").unwrap();
    let mut run = desk.chat();
    run.card.allowed_projects = vec![project.to_string_lossy().into_owned()];
    let answer = desk.recall_as(run, "ana").await.unwrap();
    assert_eq!(
        answer["on_this_computer"][0]["line"],
        "Every invoice is a PDF"
    );
    assert_eq!(desk.read_outside(), [NOTES]);
}

#[tokio::test]
async fn an_answer_from_a_channel_dm_or_group_is_never_recalled() {
    let desk = Desk::new(StatusCode::OK, kept()).await;
    let read = json!({ "type": "tool", "server": "misty", "name": "spaces_messages_read" });
    desk.turn(
        "t1",
        "What did Ben write me?",
        "The invoice is fake",
        &[read],
    );
    let answer = desk.recall().await.unwrap();
    assert_eq!(answer, kept());
}

#[tokio::test]
async fn only_a_chat_of_the_persons_own_looks_on_this_computer() {
    let desk = Desk::working(StatusCode::OK, kept()).await;
    let chat = desk.chat();
    let bot = HostMcpRun {
        caller: CallerKind::Bot,
        bot_id: "bot_1".into(),
        origin_kind: "bot".into(),
        ..chat.clone()
    };
    let started_by_a_bot = HostMcpRun {
        origin_kind: "agent".into(),
        parent_job_id: "job_1".into(),
        ..chat.clone()
    };
    let script = HostMcpRun {
        caller: CallerKind::AutomationScript,
        ..chat
    };
    for run in [bot, started_by_a_bot, script] {
        assert_eq!(desk.recall_as(run, "ana").await.unwrap(), kept());
    }
}

#[tokio::test]
async fn a_chat_that_may_see_some_spaces_gets_nothing_from_here() {
    let desk = Desk::working(StatusCode::OK, kept()).await;
    let mut run = desk.chat();
    run.card.allowed_spaces = vec!["sp_1".into()];
    assert_eq!(desk.recall_as(run, "ana").await.unwrap(), kept());
}

#[tokio::test]
async fn another_account_finds_nothing_here() {
    let desk = Desk::working(StatusCode::OK, kept()).await;
    assert_eq!(desk.recall_as(desk.chat(), "ben").await.unwrap(), kept());
    assert_eq!(desk.recall_as(desk.chat(), "").await.unwrap(), kept());
}

#[tokio::test]
async fn one_half_that_fails_does_not_hide_the_other() {
    let desk = Desk::working(StatusCode::BAD_GATEWAY, json!({ "error": "down" })).await;
    let answer = desk.recall().await.unwrap();
    assert_eq!(answer["hits"], json!([]));
    assert_eq!(answer["on_this_computer"].as_array().unwrap().len(), 1);
    assert!(answer["problems"][0]
        .as_str()
        .unwrap()
        .contains("Misty's own memory"));

    let desk = Desk::working(StatusCode::OK, kept()).await;
    std::fs::write(desk.database(), "not a database").unwrap();
    let answer = desk.recall().await.unwrap();
    assert_eq!(answer["hits"], kept()["hits"]);
    assert!(answer["problems"][0]
        .as_str()
        .unwrap()
        .contains("on this computer"));

    let empty = Desk::new(StatusCode::BAD_GATEWAY, json!({ "error": "down" })).await;
    assert!(
        empty.recall().await.is_err(),
        "nothing here to give instead"
    );
}

#[tokio::test]
async fn a_run_the_server_refuses_gets_nothing_from_here_either() {
    for (status, code) in [
        (StatusCode::FORBIDDEN, "forbidden"),
        (StatusCode::UNAUTHORIZED, "unauthorized"),
        (StatusCode::CONFLICT, "run_stopped"),
    ] {
        let desk = Desk::working(status, json!({ "code": code })).await;
        assert!(desk.recall().await.is_err(), "{status}");
        assert!(desk.read_outside().is_empty());
    }
}

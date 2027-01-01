use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::test::{mock_app, MockRuntime};
use tauri::{AppHandle, Listener};

use super::*;

fn question<'a>(id: &'a str, kind: &'a str, rememberable: bool) -> Question<'a> {
    Question {
        id,
        kind,
        control: "Send",
        reason: "Sends the reply",
        site: "mail.example.com",
        origin: "https://mail.example.com",
        rememberable,
        agent_id: "scout",
        task_id: "task-1",
        conversation_id: "chat-1",
        question: None,
    }
}

fn is_open(id: &str) -> bool {
    pending().lock().unwrap().contains_key(id)
}

async fn answer_when_asked(id: &str, allow: bool) -> Result<(), String> {
    while !is_open(id) {
        tokio::task::yield_now().await;
    }
    answer(id, allow)
}

fn heard(app: &AppHandle<MockRuntime>, event: &str) -> Arc<Mutex<Vec<Value>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = seen.clone();
    app.listen_any(event.to_owned(), move |event| {
        if let Ok(value) = serde_json::from_str(event.payload()) {
            keep.lock().unwrap().push(value);
        }
    });
    seen
}

fn about(seen: &Arc<Mutex<Vec<Value>>>, id: &str) -> Vec<Value> {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|value| value["id"] == id)
        .cloned()
        .collect()
}

#[tokio::test]
async fn an_action_runs_only_once_the_person_says_yes() {
    let app = mock_app();
    let (answer, sent) = tokio::join!(
        wait_for_answer(app.handle(), "ana", question("confirm-yes", "send", true)),
        answer_when_asked("confirm-yes", true),
    );

    assert!(sent.is_ok());
    assert!(matches!(answer, Answer::Allowed));
    assert!(!is_open("confirm-yes"));
}

#[tokio::test]
async fn saying_no_refuses_the_action_and_closes_the_question() {
    let app = mock_app();
    let (answer, sent) = tokio::join!(
        wait_for_answer(app.handle(), "ana", question("confirm-no", "delete", true)),
        answer_when_asked("confirm-no", false),
    );

    assert!(sent.is_ok());
    assert!(matches!(answer, Answer::Refused));
    assert!(!is_open("confirm-no"));
    assert_eq!(
        answer_unchecked("confirm-no"),
        Err("The question is no longer open.".to_owned())
    );
}

fn answer_unchecked(id: &str) -> Result<(), String> {
    answer(id, true)
}

#[tokio::test(start_paused = true)]
async fn nobody_answering_for_three_minutes_stops_the_action() {
    let app = mock_app();
    let started = tokio::time::Instant::now();

    let answer =
        wait_for_answer(app.handle(), "ana", question("confirm-late", "send", false)).await;

    assert!(matches!(answer, Answer::Unanswered));
    assert!(started.elapsed() >= Duration::from_secs(180));
    assert!(!is_open("confirm-late"));
    assert!(answer_unchecked("confirm-late").is_err());
}

#[tokio::test]
async fn a_payment_goes_ahead_only_with_the_persons_yes() {
    let app = mock_app();
    for yes in [true, false] {
        let answer_it = async {
            while !is_open("confirm-pay") {
                tokio::task::yield_now().await;
            }
            answer("confirm-pay", yes).unwrap();
        };
        let (answer, ()) = tokio::join!(
            wait_for_answer(
                app.handle(),
                "ana",
                question("confirm-pay", "payment", false)
            ),
            answer_it,
        );
        assert_eq!(matches!(answer, Answer::Allowed), yes);
    }
}

#[tokio::test]
async fn a_question_that_was_dropped_without_an_answer_is_unanswered() {
    let app = mock_app();
    let drop_it = async {
        while !is_open("confirm-dropped") {
            tokio::task::yield_now().await;
        }
        pending().lock().unwrap().remove("confirm-dropped");
    };
    let (answer, ()) = tokio::join!(
        wait_for_answer(
            app.handle(),
            "ana",
            question("confirm-dropped", "post", true)
        ),
        drop_it,
    );

    assert!(matches!(answer, Answer::Unanswered));
}

#[test]
fn an_answer_to_a_question_never_asked_is_refused() {
    assert_eq!(
        answer("never-asked", true),
        Err("The question is no longer open.".to_owned())
    );
}

#[tokio::test]
async fn the_question_reaches_the_persons_windows_and_closes_there() {
    let app = mock_app();
    crate::agents::run_control::windows::note_window("confirm-window", "ana-heard");
    let asked = heard(app.handle(), "misty://agent-action-confirm");
    let closed = heard(app.handle(), "misty://agent-action-confirm-closed");

    let (answer, _) = tokio::join!(
        wait_for_answer(
            app.handle(),
            "ana-heard",
            question("confirm-heard", "send", true)
        ),
        answer_when_asked("confirm-heard", true),
    );

    assert!(matches!(answer, Answer::Allowed));
    let questions = about(&asked, "confirm-heard");
    assert_eq!(questions.len(), 1);
    assert_eq!(questions[0]["kind"], "send");
    assert_eq!(questions[0]["agentId"], "scout");
    assert_eq!(questions[0]["taskId"], "task-1");
    assert_eq!(questions[0]["conversationId"], "chat-1");
    assert_eq!(questions[0]["question"], Value::Null);
    assert_eq!(
        about(&closed, "confirm-heard"),
        vec![json!({ "id": "confirm-heard" })]
    );
}

async fn first_question(asked: &Arc<Mutex<Vec<Value>>>, agent: &str) -> Value {
    loop {
        let found = asked
            .lock()
            .unwrap()
            .iter()
            .find(|value| value["agentId"] == agent)
            .cloned();
        if let Some(found) = found {
            let id = found["id"].as_str().unwrap().to_owned();
            if is_open(&id) {
                let _ = answer(&id, false);
                return found;
            }
        }
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn a_tools_question_is_never_remembered() {
    let app = mock_app();
    crate::agents::run_control::windows::note_window("tool-window", "ana-tool");
    let asked = heard(app.handle(), "misty://agent-action-confirm");

    let (answer, question) = tokio::join!(
        ask_tool(
            app.handle(),
            ToolAsk {
                account: "ana-tool",
                kind: "send",
                control: "Send message",
                reason: "",
                site: "Slack",
                agent_id: "tool-agent",
                task_id: "task-3",
                conversation_id: "chat-3",
            }
        ),
        first_question(&asked, "tool-agent"),
    );

    assert!(matches!(answer, Answer::Refused));
    assert_eq!(question["rememberable"], false);
    assert_eq!(question["origin"], "");
    assert_eq!(question["site"], "Slack");
    assert_eq!(question["conversationId"], "chat-3");
}

#[test]
fn a_question_the_server_keeps_is_shown_but_never_answered_here() {
    let app = mock_app();
    crate::agents::run_control::windows::note_window("window-9401", "ana-kept");
    let asked = heard(app.handle(), ASKED);
    let closed = heard(app.handle(), CLOSED);
    let facts = RunFacts {
        run_id: "run-1".into(),
        account: "ana-kept".into(),
        agent_id: "scout".into(),
        task_id: "task-1".into(),
        conversation_id: "chat-1".into(),
        ..RunFacts::default()
    };
    let kept = json!({
        "id": "kept-1", "run_id": "run-1", "session_id": "chat-1", "action": "teams.task_create",
        "summary": "Create a task in Design", "details": { "title": "Header" }, "page": "tasks",
        "rule": "create", "space_id": "space-1", "kind": "approval", "from": [],
    });

    show_kept(app.handle(), &facts, &kept);

    let shown = about(&asked, "kept-1");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0]["control"], "Create a task in Design");
    assert_eq!(shown[0]["conversationId"], "chat-1");
    assert_eq!(shown[0]["rememberable"], false);
    assert_eq!(shown[0]["question"], kept);
    assert!(!is_open("kept-1"));
    assert!(answer("kept-1", true).is_err());

    close_kept(app.handle(), "ana-kept", "kept-1");
    assert_eq!(about(&closed, "kept-1"), vec![json!({ "id": "kept-1" })]);
}

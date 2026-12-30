use std::sync::{Arc, LazyLock};
use std::time::Duration;

use misty_core::protocol::hub::Hub;
use misty_core::protocol::{
    ClientMessage, EngineInfo, Reply, RunInfo, RunNote, RunState, TerminalInfo,
};
use serde_json::Value;
use tokio::sync::watch;

pub(crate) const RESUME_PROMPT: &str =
    "Misty restarted while you were working. Continue where you left off.";

#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    Resume {
        run: String,
        again: String,
        body: Value,
    },
    /// Something was still open when it stopped, so it never resumes by itself.
    Leave {
        run: String,
    },
    Drop {
        run: String,
    },
}

fn body_of(run: &RunInfo) -> Option<Value> {
    serde_json::from_str(run.request.as_deref()?).ok()
}

fn has_pending_activity(body: Option<&Value>) -> bool {
    let Some(body) = body else {
        return false;
    };
    let pending_tools = body
        .get("pending_tools")
        .or_else(|| body.get("pendingTools"))
        .and_then(Value::as_array)
        .is_some_and(|items| !items.is_empty());
    let pending_gates = body
        .get("waiting")
        .and_then(Value::as_array)
        .is_some_and(|items| !items.is_empty());
    let needs_review_flag = body
        .get("needs_review")
        .or_else(|| body.get("needsReview"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    pending_tools || pending_gates || needs_review_flag
}

pub(crate) fn plan(runs: &[RunInfo], account: &str) -> Vec<Step> {
    runs.iter()
        .filter(|run| run.state == RunState::Interrupted && !run.resumed)
        .filter_map(|run| {
            let body = body_of(run);
            let again = body
                .as_ref()
                .is_some_and(|body| body["resumed_from"].is_string());
            let theirs = body
                .as_ref()
                .and_then(|body| body["account"].as_str())
                .is_some_and(|owner| owner != account);
            if theirs {
                return None;
            }
            let needs_review = run.needs_review || has_pending_activity(body.as_ref());
            if needs_review {
                return Some(Step::Leave {
                    run: run.run_id.clone(),
                });
            }
            match (body, run.session_id.as_deref()) {
                (Some(mut body), Some(session)) if !again && body["engine"].is_object() => {
                    body["prompt"] = Value::String(RESUME_PROMPT.into());
                    body["attachments"] = Value::Array(Vec::new());
                    body["engine"]["fresh"] = Value::Bool(false);
                    body["engine"]["session_id"] = Value::String(session.to_owned());
                    body["resumed_from"] = Value::String(run.run_id.clone());
                    Some(Step::Resume {
                        run: run.run_id.clone(),
                        again: format!("{}-resumed", run.run_id),
                        body,
                    })
                }
                _ => Some(Step::Drop {
                    run: run.run_id.clone(),
                }),
            }
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub(crate) enum Keep {
    Follow,
    Close,
    Leave,
}

pub(crate) fn keep(info: &EngineInfo, account: &str, known: bool) -> Keep {
    if known || info.account != account {
        Keep::Leave
    } else if info.open_turn.is_some() {
        Keep::Follow
    } else {
        Keep::Close
    }
}

pub(crate) fn adoptable_terminals(terminals: &[TerminalInfo], account: &str) -> Vec<TerminalInfo> {
    if account.is_empty() {
        return Vec::new();
    }
    terminals
        .iter()
        .filter(|info| info.running && info.account.as_deref() == Some(account))
        .cloned()
        .collect()
}

pub(crate) async fn adopt_terminals(hub: &Arc<Hub>, account: &str) {
    let Ok(Reply::Terminals(terminals)) = hub.request(ClientMessage::TerminalList).await else {
        return;
    };
    let matched = adoptable_terminals(&terminals, account);
    crate::project::terminal::record_adoptable(account, &matched);
}

pub(crate) async fn adopt_engines(hub: &Arc<Hub>, account: &str) {
    let Ok(Reply::Engines(sessions)) = hub.request(ClientMessage::EngineList).await else {
        return;
    };
    for info in sessions {
        match keep(&info, account, crate::engines::hosted::known(&info.session)) {
            Keep::Leave => {}
            Keep::Close => {
                crate::engines::own_turns::show_ended(&info).await;
                let _ = hub
                    .request(ClientMessage::EngineClose {
                        session: info.session.clone(),
                    })
                    .await;
            }
            Keep::Follow => crate::engines::adopt_hosted(&info),
        }
    }
}

/// The account whose agents were found again since the app connected to the background program.
static FOUND: LazyLock<watch::Sender<String>> = LazyLock::new(|| watch::Sender::new(String::new()));

pub(crate) fn note_found(account: &str) {
    FOUND.send_replace(account.to_owned());
}

/// Waits until the agents that kept working while the app was closed are known again. Before that, a turn that still
/// runs looks like one that was cut off.
pub(crate) async fn wait_found(account: impl Fn() -> Option<String>, wait: Duration) -> bool {
    let mut found = FOUND.subscribe();
    let known = found.wait_for(|found| account().as_ref() == Some(found));
    let known = tokio::time::timeout(wait, known).await;
    known.is_ok_and(|known| known.is_ok())
}

pub(crate) async fn after_connect(hub: &Arc<Hub>, account: &str) {
    let Ok(Reply::Runs(runs)) = hub.request(ClientMessage::RunList).await else {
        return;
    };
    for step in plan(&runs, account) {
        match step {
            Step::Resume { run, again, body } => {
                let _ = hub
                    .request(ClientMessage::RunNote {
                        run_id: run.clone(),
                        note: RunNote::State(RunState::Resumed),
                    })
                    .await;
                let _ = hub.request(ClientMessage::RunForget { run_id: run }).await;
                if let Some(app) = crate::engines::runs::app() {
                    if let Err(error) = crate::engines::runs::start(&app, again, body).await {
                        eprintln!("An interrupted run couldn't resume: {error}");
                    }
                }
            }
            Step::Leave { run } => {
                let _ = hub
                    .request(ClientMessage::RunNote {
                        run_id: run,
                        note: RunNote::Handled,
                    })
                    .await;
            }
            Step::Drop { run } => {
                let _ = hub.request(ClientMessage::RunForget { run_id: run }).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: &str, state: RunState, session: bool, request: Option<Value>) -> RunInfo {
        RunInfo {
            run_id: id.into(),
            state,
            engine: Some("claude".into()),
            agent: Some("Scout".into()),
            session_id: session.then(|| "sess".into()),
            request: request.map(|body| body.to_string()),
            processes: Vec::new(),
            exit: None,
            resumed: false,
            started_at_ms: 0,
            request_id: None,
            needs_review: false,
        }
    }

    fn engine(account: &str, open: bool) -> EngineInfo {
        EngineInfo {
            session: "acct\nconv\nr1".into(),
            run_id: "r1".into(),
            account: account.into(),
            engine: "claude".into(),
            folder: None,
            open_turn: open.then(|| "r1".into()),
            native_session: Some("sess".into()),
            seq: 7,
            turn_from: 3,
            request: None,
            waiting: Vec::new(),
        }
    }

    #[test]
    fn adoptable_terminals_keeps_only_running_terminals_for_current_account() {
        let mk = |id: &str, account: Option<&str>, running: bool| TerminalInfo {
            id: id.into(),
            account: account.map(str::to_owned),
            window: "w1".into(),
            folder: "/work".into(),
            seq: 4,
            created: false,
            running,
            title: Some("zsh".into()),
            resume_command: None,
            agent: None,
            state: misty_core::protocol::AgentState::Unknown,
            custom_label: None,
            cwd: None,
        };
        let list = vec![
            mk("t-mine", Some("acct"), true),
            mk("t-stopped", Some("acct"), false),
            mk("t-none", None, true),
            mk("t-empty", Some(""), true),
            mk("t-other", Some("other"), true),
        ];
        let adopted = adoptable_terminals(&list, "acct");
        assert_eq!(adopted.len(), 1);
        assert_eq!(adopted[0].id, "t-mine");
        assert!(adoptable_terminals(&list, "").is_empty());
    }

    #[tokio::test]
    async fn a_window_waits_until_the_agents_of_its_own_account_were_found_again() {
        let me = || Some("me".to_owned());
        assert!(!wait_found(me, Duration::from_millis(20)).await);
        let waits = tokio::spawn(wait_found(me, Duration::from_secs(5)));
        note_found("someone-else");
        assert!(!wait_found(me, Duration::from_millis(20)).await);
        note_found("me");
        assert!(waits.await.unwrap());
        assert!(wait_found(me, Duration::ZERO).await);
        assert!(!wait_found(|| None, Duration::ZERO).await);
    }

    #[test]
    fn a_new_misty_follows_only_its_own_open_turns_and_closes_the_rest() {
        assert_eq!(keep(&engine("acct", true), "acct", false), Keep::Follow);
        assert_eq!(keep(&engine("acct", false), "acct", false), Keep::Close);
        assert_eq!(keep(&engine("other", true), "acct", false), Keep::Leave);
        assert_eq!(keep(&engine("acct", true), "acct", true), Keep::Leave);
    }

    fn body(account: &str) -> Value {
        serde_json::json!({
            "account": account,
            "prompt": "write the report",
            "attachments": [{ "name": "a.png" }],
            "engine": { "id": "claude", "fresh": true },
        })
    }

    #[test]
    fn an_interrupted_run_with_a_session_resumes_once_with_the_fixed_prompt() {
        let steps = plan(
            &[run("r1", RunState::Interrupted, true, Some(body("acct")))],
            "acct",
        );
        let [Step::Resume { run, again, body }] = steps.as_slice() else {
            panic!("expected one resume, got {steps:?}");
        };
        assert_eq!(run, "r1");
        assert_eq!(again, "r1-resumed");
        assert_eq!(body["prompt"], RESUME_PROMPT);
        assert_eq!(body["attachments"], serde_json::json!([]));
        assert_eq!(body["engine"]["fresh"], false);
        assert_eq!(body["engine"]["session_id"], "sess");
        assert_eq!(body["resumed_from"], "r1");
        assert_eq!(body["account"], "acct");
    }

    #[test]
    fn a_resumed_run_that_is_interrupted_again_is_dropped_not_resumed_again() {
        let mut again = body("acct");
        again["resumed_from"] = Value::String("r1".into());
        let steps = plan(
            &[run("r1-resumed", RunState::Interrupted, true, Some(again))],
            "acct",
        );
        assert_eq!(
            steps,
            [Step::Drop {
                run: "r1-resumed".into()
            }]
        );
    }

    #[test]
    fn runs_that_cant_resume_here_are_dropped_or_left() {
        let mut resumed = run("r5", RunState::Interrupted, true, Some(body("acct")));
        resumed.resumed = true;
        let mut open = run("r3", RunState::Interrupted, true, Some(body("acct")));
        open.needs_review = true;
        let steps = plan(
            &[
                run("r2", RunState::Interrupted, false, Some(body("acct"))),
                open,
                run(
                    "r4",
                    RunState::Interrupted,
                    true,
                    Some(body("someone-else")),
                ),
                resumed,
                run("r6", RunState::Running, true, Some(body("acct"))),
                run("r7", RunState::Exited, true, Some(body("acct"))),
            ],
            "acct",
        );
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0], Step::Drop { run: "r2".into() });
        assert_eq!(steps[1], Step::Leave { run: "r3".into() });
    }

    #[test]
    fn interrupted_run_marked_needs_review_is_left_not_silently_resumed() {
        let mut ambiguous = run("r-ambig", RunState::Interrupted, true, Some(body("acct")));
        ambiguous.needs_review = true;
        let steps = plan(&[ambiguous], "acct");
        assert_eq!(
            steps,
            [Step::Leave {
                run: "r-ambig".into(),
            }]
        );
    }
}

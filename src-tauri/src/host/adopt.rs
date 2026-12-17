use std::sync::Arc;

use protocol::hub::Hub;
use protocol::{
    ClientMessage, EngineInfo, Reply, RunInfo, RunNote, RunState, TerminalInfo, ThreadRef,
};
use serde_json::Value;

pub(crate) const RESUME_PROMPT: &str =
    "Misty restarted while you were working. Continue where you left off.";

#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    Resume {
        run: String,
        again: String,
        body: Value,
    },
    Tell {
        run: String,
        thread: ThreadRef,
        agent: Option<String>,
    },
    Drop {
        run: String,
    },
}

fn body_of(run: &RunInfo) -> Option<Value> {
    serde_json::from_str(run.request.as_deref()?).ok()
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
            if let Some(thread) = run.thread.clone() {
                return Some(Step::Tell {
                    run: run.run_id.clone(),
                    thread,
                    agent: run.agent.clone(),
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

pub(crate) async fn adopt_tokens(hub: &Arc<Hub>) {
    let Ok(Reply::McpTokens(tokens)) = hub.request(ClientMessage::McpTokens).await else {
        return;
    };
    for (token, run) in tokens {
        crate::engines::mcp::adopt_token(&token, &run);
    }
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
    } else if info.thread.is_none() && info.open_turn.is_some() {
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
    if !matched.is_empty() {
        if let Some(app) = crate::engines::runs::app() {
            use tauri::Emitter as _;
            let _ = app.emit(
                "misty://host-terminals-adopted",
                serde_json::json!({ "count": matched.len() }),
            );
        }
    }
}

pub(crate) async fn adopt_engines(hub: &Arc<Hub>, account: &str) {
    let Ok(Reply::Engines(sessions)) = hub.request(ClientMessage::EngineList).await else {
        return;
    };
    for info in sessions {
        match keep(&info, account, crate::engines::hosted::known(&info.session)) {
            Keep::Leave => {}
            Keep::Close => {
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
            Step::Tell { run, thread, agent } => {
                let _ = hub
                    .request(ClientMessage::RunNote {
                        run_id: run.clone(),
                        note: RunNote::Handled,
                    })
                    .await;
                if let Some(app) = crate::engines::runs::app() {
                    use tauri::Emitter as _;
                    let _ = app.emit(
                        "misty://host-run-interrupted",
                        serde_json::json!({
                            "runId": run,
                            "agent": agent,
                            "spaceId": thread.space,
                            "channelId": thread.channel,
                            "threadId": thread.thread,
                        }),
                    );
                }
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

    fn run(
        id: &str,
        state: RunState,
        thread: bool,
        session: bool,
        request: Option<Value>,
    ) -> RunInfo {
        RunInfo {
            run_id: id.into(),
            state,
            engine: Some("claude".into()),
            agent: Some("Scout".into()),
            session_id: session.then(|| "sess".into()),
            thread: thread.then(|| ThreadRef {
                space: "s".into(),
                channel: "c".into(),
                thread: "t".into(),
            }),
            request: request.map(|body| body.to_string()),
            processes: Vec::new(),
            exit: None,
            resumed: false,
            started_at_ms: 0,
        }
    }

    fn engine(account: &str, thread: bool, open: bool) -> EngineInfo {
        EngineInfo {
            session: "acct\nconv\nr1".into(),
            run_id: "r1".into(),
            account: account.into(),
            thread: thread.then(|| ThreadRef {
                space: "s".into(),
                channel: "c".into(),
                thread: "t".into(),
            }),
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
            state: protocol::AgentState::Unknown,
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

    #[test]
    fn a_new_misty_follows_only_its_own_turns_outside_threads_and_closes_the_rest() {
        assert_eq!(
            keep(&engine("acct", false, true), "acct", false),
            Keep::Follow
        );
        assert_eq!(
            keep(&engine("acct", false, false), "acct", false),
            Keep::Close
        );
        assert_eq!(
            keep(&engine("acct", true, true), "acct", false),
            Keep::Close
        );
        assert_eq!(
            keep(&engine("other", false, true), "acct", false),
            Keep::Leave
        );
        assert_eq!(
            keep(&engine("acct", false, true), "acct", true),
            Keep::Leave
        );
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
            &[run(
                "r1",
                RunState::Interrupted,
                false,
                true,
                Some(body("acct")),
            )],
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
            &[run(
                "r1-resumed",
                RunState::Interrupted,
                false,
                true,
                Some(again),
            )],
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
    fn runs_that_cant_resume_here_are_told_dropped_or_left() {
        let mut resumed = run("r5", RunState::Interrupted, false, true, Some(body("acct")));
        resumed.resumed = true;
        let steps = plan(
            &[
                run(
                    "r2",
                    RunState::Interrupted,
                    false,
                    false,
                    Some(body("acct")),
                ),
                run("r3", RunState::Interrupted, true, true, Some(body("acct"))),
                run(
                    "r4",
                    RunState::Interrupted,
                    false,
                    true,
                    Some(body("someone-else")),
                ),
                resumed,
                run("r6", RunState::Running, false, true, Some(body("acct"))),
                run("r7", RunState::Exited, false, true, Some(body("acct"))),
            ],
            "acct",
        );
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0], Step::Drop { run: "r2".into() });
        assert!(
            matches!(&steps[1], Step::Tell { run, agent, .. } if run == "r3" && agent.as_deref() == Some("Scout"))
        );
    }
}

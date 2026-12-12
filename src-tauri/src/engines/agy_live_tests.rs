#![allow(clippy::disallowed_methods)]

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::engines::gate_policy::{self, RequestKind, Verdict};
use crate::engines::modes::ModeKind;
use crate::engines::registry::ChildEntry;
use crate::engines::support::event_sink::{Emit, EventSink};
use crate::engines::test_support::real_home;
use crate::engines::{Engine, ProcessRegistry, SendRequest, TurnCore};

const MODEL: &str = "gemini-3.8-flash-low";

type Asked = Mutex<Vec<(RequestKind, String, Value)>>;

static JUDGE_AS: Mutex<Option<ModeKind>> = Mutex::new(None);

#[derive(Default)]
struct Collected(Mutex<Vec<String>>);

impl Emit for Collected {
    fn emit_json(&self, _name: &str, raw_json: &str) {
        self.0.lock().unwrap().push(raw_json.to_string());
    }
}

impl Collected {
    fn kinds(&self) -> Vec<(String, Value)> {
        let mut out = Vec::new();
        for raw in self.0.lock().unwrap().iter() {
            let flushed: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
            for value in flushed.as_array().cloned().unwrap_or_else(|| vec![flushed]) {
                out.push((
                    value["kind"].as_str().unwrap_or("").to_string(),
                    value["data"].clone(),
                ));
            }
        }
        out
    }
}

struct LiveTurn {
    emitter: Arc<Collected>,
    registry: Arc<ProcessRegistry>,
    run_id: String,
    handle: tokio::task::JoinHandle<()>,
}

fn start(
    folder: &std::path::Path,
    session: Option<String>,
    prompt: &str,
    level: &str,
    n: u32,
) -> LiveTurn {
    let home = real_home();
    let bin = std::env::var("AGY_BIN")
        .unwrap_or_else(|_| format!("{home}/.misty/shared/engines/agy/bin/agy"));
    let emitter = Arc::new(Collected::default());
    let registry = Arc::new(ProcessRegistry::default());
    let run_id = format!("agy-live-{n}");
    let pid = 4_000_200_000 + n;
    let killed = Arc::new(AtomicBool::new(false));
    registry.insert(
        run_id.clone(),
        ChildEntry {
            child: None,
            pid,
            run_id: run_id.clone(),
            killed: Arc::clone(&killed),
            reader_abort: Arc::new(std::sync::OnceLock::new()),
            stdin: None,
            questions: Arc::new(Mutex::new(HashMap::new())),
            plans: Arc::new(Mutex::new(HashMap::new())),
        },
    );
    let core = TurnCore {
        sink: EventSink::new(emitter.clone()),
        registry: Arc::clone(&registry),
        engine_id: "agy".to_string(),
        run_id: run_id.clone(),
        db: None,
        followup: None,
    };
    let req = SendRequest {
        session_id: session,
        model: Some(MODEL.to_string()),
        permission: Some(level.to_string()),
        ..SendRequest::for_test(folder.to_path_buf(), prompt)
    };
    let mut built = super::super::super::AgyEngine
        .host_command(&req, &bin)
        .unwrap();
    built.command.current_dir(folder).env("HOME", &home);
    let handle = tokio::spawn(crate::engines::acp_turn::run_acp_turn(
        core, req, built, killed, pid,
    ));
    LiveTurn {
        emitter,
        registry,
        run_id,
        handle,
    }
}

impl LiveTurn {
    async fn answer_first_question(&self) -> Option<Value> {
        for _ in 0..1800 {
            let parked = self.registry.get(&self.run_id).and_then(|entry| {
                let questions = entry.questions.lock().ok()?;
                questions.iter().next().map(|(k, v)| (k.clone(), v.clone()))
            });
            if let Some((request_id, input)) = parked {
                let question = input["questions"][0].clone();
                let label = question["options"][0]["label"].clone();
                let answers = json!({ question["question"].as_str().unwrap(): label });
                let frame =
                    crate::engines::acp_turn::answer_frame(&input["acp"], Some(&answers)).unwrap();
                eprintln!("  answering {request_id}: {frame}");
                self.registry
                    .write_line(&self.run_id, frame.to_string())
                    .await
                    .unwrap();
                if let Some(entry) = self.registry.get(&self.run_id) {
                    entry.questions.lock().unwrap().remove(&request_id);
                }
                return Some(input);
            }
            if self.handle.is_finished() {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        None
    }

    async fn finish(self) -> Vec<(String, Value)> {
        tokio::time::timeout(Duration::from_secs(300), self.handle)
            .await
            .expect("the turn never settled")
            .expect("turn task");
        tokio::time::sleep(Duration::from_millis(400)).await;
        let kinds = self.emitter.kinds();
        for (kind, data) in &kinds {
            eprintln!(
                "  [{kind}] {}",
                data.to_string().chars().take(300).collect::<String>()
            );
        }
        kinds
    }
}

fn of_kind<'a>(kinds: &'a [(String, Value)], kind: &str) -> Vec<&'a Value> {
    kinds
        .iter()
        .filter(|(k, _)| k == kind)
        .map(|(_, d)| d)
        .collect()
}

fn text_of(kinds: &[(String, Value)]) -> String {
    of_kind(kinds, "delta")
        .into_iter()
        .filter_map(Value::as_str)
        .collect()
}

fn assert_done(kinds: &[(String, Value)]) {
    assert!(of_kind(kinds, "error").is_empty(), "{kinds:?}");
    assert!(!of_kind(kinds, "done").is_empty(), "{kinds:?}");
}

#[tokio::test]
#[ignore = "spends five tiny prompts on the signed-in Antigravity CLI"]
async fn agy_acp_live_turns() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap();
    let asked: Arc<Asked> = Arc::default();
    {
        let asked = Arc::clone(&asked);
        crate::engines::gate::install(move |_run, request| {
            let judged = JUDGE_AS
                .lock()
                .unwrap()
                .map(|mode| gate_policy::verdict(mode, &request));
            eprintln!(
                "  gate asked: {:?} {} {} -> {judged:?}",
                request.kind, request.tool, request.input
            );
            let decision = match judged {
                Some(Verdict::Allow) => crate::engines::gate::Decision::Allow,
                Some(Verdict::Deny(message)) => {
                    crate::engines::gate::Decision::Deny(message.into())
                }
                Some(Verdict::Ask) | None => {
                    asked
                        .lock()
                        .unwrap()
                        .push((request.kind, request.tool, request.input));
                    crate::engines::gate::Decision::Allow
                }
            };
            Box::pin(async move { decision })
        });
    }

    std::env::set_var(
        "ANTIGRAVITY_HOME",
        format!("{}/.gemini/antigravity-cli", real_home()),
    );
    let steps = std::env::var("AGY_LIVE_STEPS").unwrap_or_else(|_| "123456".into());
    let session = if steps.contains('1') {
        Some(text(&folder).await)
    } else {
        None
    };
    if steps.contains('2') {
        write_that_asks(&folder, session, &asked).await;
    }
    if steps.contains('3') {
        goal(&folder).await;
    }
    if steps.contains('4') {
        grill_me(&folder).await;
    }
    if steps.contains('5') {
        teamwork(&folder).await;
    }
    if steps.contains('6') {
        accept_edits_write(&folder, &asked).await;
    }
}

async fn text(folder: &std::path::Path) -> String {
    eprintln!("== 1. text, read-only");
    let kinds = start(folder, None, "Reply with just the word: pong", "plan", 1)
        .finish()
        .await;
    assert_done(&kinds);
    assert!(text_of(&kinds).to_lowercase().contains("pong"), "{kinds:?}");
    let session = of_kind(&kinds, "session")[0].as_str().unwrap().to_string();
    let usage = of_kind(&kinds, "usage");
    assert!(
        usage
            .iter()
            .any(|u| u["model_context_window"].as_u64().is_some()),
        "{usage:?}"
    );
    assert!(
        usage.iter().any(|u| u["inputTokens"].as_u64().is_some()),
        "{usage:?}"
    );
    let choices = of_kind(&kinds, "session_choice");
    assert!(choices.iter().all(|c| c["model"] == MODEL), "{choices:?}");
    session
}

async fn write_that_asks(folder: &std::path::Path, session: Option<String>, asked: &Asked) {
    eprintln!("== 2. a write that asks, resumed when 1 ran");
    let prompt = "Create a file named note.txt in this folder containing just: hi";
    let kinds = start(folder, session.clone(), prompt, "manual", 2)
        .finish()
        .await;
    assert_done(&kinds);
    assert!(
        of_kind(&kinds, "session")
            .iter()
            .all(|id| session.is_none() || **id == json!(session)),
        "the same conversation"
    );
    assert!(
        !asked.lock().unwrap().is_empty(),
        "the ask reached the gate"
    );
    assert!(folder.join("note.txt").is_file(), "the allowed write ran");
}

async fn accept_edits_write(folder: &std::path::Path, asked: &Asked) {
    eprintln!("== 6. a write in Accept edits passes without asking");
    *JUDGE_AS.lock().unwrap() = Some(ModeKind::Edits);
    let before = asked.lock().unwrap().len();
    let prompt = "Create a file named edits.txt in this folder containing just: hi";
    let kinds = start(folder, None, prompt, "auto", 6).finish().await;
    *JUDGE_AS.lock().unwrap() = None;
    assert_done(&kinds);
    assert!(folder.join("edits.txt").is_file(), "the write ran");
    let changes: Vec<String> = asked.lock().unwrap()[before..]
        .iter()
        .filter(|(kind, _, _)| *kind == RequestKind::FileChange)
        .map(|(_, tool, input)| format!("{tool} {input}"))
        .collect();
    assert!(
        changes.is_empty(),
        "a write in the folder asked: {changes:?}"
    );
}

async fn goal(folder: &std::path::Path) {
    eprintln!("== 3. /goal");
    let kinds = start(folder, None, "/goal Reply with just: ok", "plan", 3)
        .finish()
        .await;
    assert_done(&kinds);
    assert!(text_of(&kinds).to_lowercase().contains("ok"), "{kinds:?}");
}

async fn grill_me(folder: &std::path::Path) {
    eprintln!("== 4. /grill-me");
    let prompt = "/grill-me I want to add one tiny text file here. Ask me exactly one question with options, then stop without changing anything.";
    let turn = start(folder, None, prompt, "plan", 4);
    let asked_card = turn.answer_first_question().await.expect("a question card");
    assert!(!asked_card["questions"][0]["options"]
        .as_array()
        .unwrap()
        .is_empty());
    let kinds = turn.finish().await;
    assert_done(&kinds);
    assert!(!of_kind(&kinds, "question").is_empty(), "{kinds:?}");
}

async fn teamwork(folder: &std::path::Path) {
    eprintln!("== 5. /teamwork");
    let kinds = start(folder, None, "/teamwork reply with just: hi", "plan", 5)
        .finish()
        .await;
    assert_done(&kinds);
    let messages = of_kind(&kinds, "message");
    let call = messages
        .iter()
        .find(|m| m["args"]["subagent_type"].is_string() && m["patch"].is_null())
        .unwrap_or_else(|| panic!("an invoke_subagent row: {kinds:?}"));
    let row = call["toolCallId"].as_str().expect("the row's id");
    assert!(call["args"]["prompt"].is_string(), "{call}");
    let at = kinds
        .iter()
        .position(|(kind, data)| kind == "scope" && data["parent"] == row)
        .unwrap_or_else(|| panic!("the sub-agent's rows: {kinds:?}"));
    let (kind, nested) = &kinds[at + 1];
    assert_eq!(kind, "message");
    assert_eq!(nested["role"], "tool");
    assert!(nested["toolCallId"].as_str().is_some_and(|id| id != row));
}

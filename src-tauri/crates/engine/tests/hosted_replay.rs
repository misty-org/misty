#![allow(
    clippy::disallowed_methods,
    reason = "tests read the fixtures in testdata and make throwaway folders"
)]
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::adapter::{RuntimePolicy, Selection, TurnInput};
use engine::gate::AskEverything;
use engine::hosted::{self, Call, Driver, Hooks, HostedSpec};
use engine::items::{InputIntent, ItemBody};
use engine::modes::MistyMode;
use engine::output::{EngineOutput, FailureClass, TerminalOutcome, TurnTerminal};
use engine::replay::{FAKE_FOLDER_ENV, FAKE_TRANSCRIPT_ENV};
use engine::transport::LocalSpawner;
use engine::turn_runner::{Caps, SendOutcome};
use engine::{EngineKind, ThreadId, TurnId};
use serde_json::Value;
use tokio::sync::mpsc;

const WAIT: Duration = Duration::from_secs(20);

fn fixture(engine: &str, name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(engine)
        .join(format!("{name}.ndjson"))
}

struct Hosted {
    driver: Arc<dyn Driver>,
    outputs: mpsc::UnboundedReceiver<EngineOutput>,
    seen: Vec<EngineOutput>,
    frames: Arc<Mutex<Vec<Value>>>,
    _folder: tempfile::TempDir,
}

fn spec(
    engine: EngineKind,
    fixture: PathBuf,
    folder: &std::path::Path,
    mode: MistyMode,
) -> HostedSpec {
    HostedSpec {
        engine,
        thread: ThreadId::from("thread-1"),
        folder: folder.to_path_buf(),
        extra_dirs: vec![],
        binary: PathBuf::from(env!("CARGO_BIN_EXE_fake-engine")),
        env: vec![
            (
                FAKE_TRANSCRIPT_ENV.into(),
                fixture.to_string_lossy().into_owned(),
            ),
            (
                FAKE_FOLDER_ENV.into(),
                folder.to_string_lossy().into_owned(),
            ),
        ],
        resume: None,
        selection: Selection::default(),
        policy: RuntimePolicy::of(mode, engine == EngineKind::Codex),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: vec![],
        reported_modes: vec![],
        thread_config: Value::Null,
        writable: vec![],
        observe: vec![],
        caps: Caps::default(),
        interrupt_timeout_ms: None,
    }
}

fn open(tune: impl FnOnce(&std::path::Path) -> HostedSpec) -> Hosted {
    let folder = tempfile::tempdir().unwrap();
    let spec = tune(folder.path());
    let wire = serde_json::to_string(&spec).unwrap();
    let spec: HostedSpec = serde_json::from_str(&wire).unwrap();
    let (send, outputs) = mpsc::unbounded_channel();
    let frames: Arc<Mutex<Vec<Value>>> = Arc::default();
    let kept = Arc::clone(&frames);
    let driver = hosted::open(
        &spec,
        Hooks {
            spawner: Arc::new(LocalSpawner),
            gate: Arc::new(AskEverything),
            frames: Some(Arc::new(move |frame: &Value| {
                kept.lock().unwrap().push(frame.clone());
            })),
            out: Arc::new(move |output| {
                let _ = send.send(output);
            }),
            waker: None,
        },
    );
    Hosted {
        driver,
        outputs,
        seen: Vec::new(),
        frames,
        _folder: folder,
    }
}

fn turn(id: &str, text: &str) -> TurnInput {
    TurnInput {
        turn: TurnId::from(id),
        text: text.into(),
        attachments: vec![],
        sender: "ana".into(),
        intent: InputIntent::TurnStart,
    }
}

impl Hosted {
    async fn terminal(&mut self, turn: &str) -> TurnTerminal {
        let turn = TurnId::from(turn);
        loop {
            let next = tokio::time::timeout(WAIT, self.outputs.recv())
                .await
                .expect("the engine went quiet")
                .expect("the outputs ended");
            let done = match &next {
                EngineOutput::Terminal(terminal) if terminal.turn_id == turn => {
                    Some(terminal.clone())
                }
                _ => None,
            };
            self.seen.push(next);
            if let Some(done) = done {
                return done;
            }
        }
    }
}

#[tokio::test]
async fn a_hosted_claude_session_runs_a_turn_from_its_spec_alone() {
    let mut hosted = open(|folder| {
        let mut spec = spec(
            EngineKind::Claude,
            fixture("claude", "plain_answer"),
            folder,
            MistyMode::Supervised,
        );
        spec.selection = Selection::new(Some("haiku".into()), None, None);
        spec.observe = vec!["system/init".into()];
        spec
    });
    let sent = hosted
        .driver
        .send(
            turn("t1", "Reply with exactly the word: ready"),
            "c1".into(),
        )
        .await;
    assert_eq!(sent, Ok(SendOutcome::Started));
    let terminal = hosted.terminal("t1").await;
    assert_eq!(terminal.outcome, TerminalOutcome::Completed);
    assert!(hosted.seen.iter().any(|output| matches!(
        output,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::AssistantMessage { text, .. } if text.to_lowercase().contains("ready"))
    )));
    assert!(hosted.driver.native_session().is_some());
    assert_eq!(hosted.driver.open_turn(), None);
    assert_eq!(
        hosted.driver.call(Call::Running).await,
        Ok(Value::Bool(true))
    );
    let frames = hosted.frames.lock().unwrap().clone();
    assert!(!frames.is_empty());
    assert!(frames
        .iter()
        .all(|frame| frame["type"] == "system" && frame["subtype"] == "init"));
    hosted.driver.close().await;
    assert_eq!(
        hosted.driver.call(Call::Running).await,
        Ok(Value::Bool(false))
    );
}

#[tokio::test]
async fn a_codex_token_cap_counts_a_turn_once_when_codex_reports_running_totals() {
    let mut hosted = open(|folder| {
        let mut spec = spec(
            EngineKind::Codex,
            fixture("codex", "usage_turn_totals"),
            folder,
            MistyMode::AcceptEdits,
        );
        spec.selection = Selection::new(None, Some("low".into()), None);
        spec.caps = Caps {
            turn_tokens: Some(15_000),
            turn_cost_usd: None,
        };
        spec
    });
    let sent = hosted
        .driver
        .send(turn("t1", "Reply with exactly the word: pong"), "c1".into())
        .await;
    assert_eq!(sent, Ok(SendOutcome::Started));
    let terminal = hosted.terminal("t1").await;
    assert_eq!(terminal.outcome, TerminalOutcome::Completed);
    let reported: Vec<u64> = hosted
        .seen
        .iter()
        .filter_map(|output| match output {
            EngineOutput::UsageUpdated(usage) => Some(usage.total),
            _ => None,
        })
        .collect();
    assert_eq!(reported, vec![8_003, 13_828]);
    assert!(reported.iter().sum::<u64>() > 15_000);
    assert!(!hosted.seen.iter().any(|output| matches!(
        output,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::Error { failure, .. } if failure.class == FailureClass::CapReached)
    )));
    hosted.driver.close().await;
}

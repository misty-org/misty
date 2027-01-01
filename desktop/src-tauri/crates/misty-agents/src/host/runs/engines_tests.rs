use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::engine::approvals::ApprovalDecision;
use crate::engine::harness::{RuntimePolicy, Selection};
use crate::engine::items::{ItemBody, ItemStatus};
use crate::engine::modes::MistyMode;
use crate::engine::output::{EngineOutput, TerminalOutcome};
use crate::engine::turn_runner::{Caps, SendOutcome};
use crate::engine::{EngineKind, ThreadId};
use misty_core::project::run_files::Before;
use misty_core::project::run_log::RunStep;
use misty_core::protocol::{HostEvent, Reply};
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

use super::*;

fn engines(root: &Path, runtime: &tokio::runtime::Runtime) -> (Arc<Engines>, Arc<Clients>) {
    let clients = Arc::new(Clients::default());
    let settings = crate::host::settings::Settings::load(root.join("settings.json"));
    let runs = Runs::new(
        Arc::new(crate::host::runs::journal::Journal::new(root.join("runs"))),
        clients.clone(),
        Arc::new(crate::host::notify::Notices::native(Arc::new(settings))),
        root.join("api.sock"),
        None,
    );
    let processes = Processes::new(runs.clone());
    let engines = Engines::new(clients.clone(), runs, processes, runtime.handle().clone());
    (engines, clients)
}

/// What one watcher of the host's sessions is told.
fn watch(clients: &Clients, id: u64) -> UnboundedReceiver<HostEvent> {
    let (said, events) = unbounded_channel();
    clients.insert_sink(
        id,
        Arc::new(move |event| {
            let _ = said.send(event);
        }),
    );
    events
}

/// The first line asks it to show its steps, and the second is the message.
const SCRIPT: &str = r#"#!/bin/sh
read line
read line
echo '{"type":"system","subtype":"init","session_id":"sess-h","model":"haiku","tools":[],"mcp_servers":[]}'
echo '{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"python3 -c 1","description":"Run python"},"tool_use_id":"toolu_1","display_name":"Bash"}}'
read answer
printf '%s\n' "$answer" > answered.txt
echo '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"sess-h","usage":{"input_tokens":1,"output_tokens":1}}'
cat > /dev/null
"#;

fn engine_script(folder: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = folder.join("fake-claude");
    std::fs::write(&path, SCRIPT).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn spec(folder: &Path) -> String {
    serde_json::to_string(&HostedSpec {
        engine: EngineKind::Claude,
        thread: ThreadId::from("conv-1"),
        folder: folder.to_path_buf(),
        extra_dirs: vec![],
        binary: engine_script(folder),
        env: vec![("PATH".into(), "/usr/bin:/bin".into())],
        resume: None,
        selection: Selection::default(),
        policy: RuntimePolicy::of(MistyMode::Supervised, false),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: vec![],
        reported_modes: vec![],
        thread_config: Value::Null,
        writable: vec![],
        observe: vec!["system/init".into()],
        caps: Caps::default(),
        interrupt_timeout_ms: None,
    })
    .unwrap()
}

async fn next_event(
    events: &mut UnboundedReceiver<HostEvent>,
    mut want: impl FnMut(&HostEvent) -> bool,
) -> HostEvent {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let event = events.recv().await.unwrap();
            if want(&event) {
                return event;
            }
        }
    })
    .await
    .expect("the host went quiet")
}

fn output_of(event: &HostEvent) -> Option<(u64, EngineOutput)> {
    match event {
        HostEvent::EngineOutput { seq, output, .. } => {
            Some((*seq, serde_json::from_str(output).unwrap()))
        }
        _ => None,
    }
}

fn is_card(output: &EngineOutput, status: ItemStatus) -> bool {
    matches!(output, EngineOutput::ItemUpserted(item)
        if matches!(item.body, ItemBody::ApprovalRequest { .. }) && item.status == status)
}

#[test]
fn a_waiting_card_is_kept_for_a_new_watcher_and_answered_once() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (engines, clients) = engines(root.path(), &runtime);
    let session = "acct\nconv-1";
    runtime.block_on(async {
        let mut events = watch(&clients, 7);
        let request = OpenRequest {
            session: session.into(),
            run_id: "run-e".into(),
            account: "acct".into(),
            spec: spec(&folder),
            wake: false,
        };
        assert!(matches!(engines.open(7, request), Ok(Reply::Engine(_))));
        let input = json!({
            "turn": "run-e",
            "text": "go",
            "attachments": [],
            "sender": "acct",
            "intent": "turn_start",
        });
        let sent = engines
            .send(
                session,
                "run-e".into(),
                &input.to_string(),
                "run-e".into(),
                vec![],
            )
            .unwrap();
        let Reply::Engine(sent) = sent.await.unwrap() else {
            panic!("a send answers with its outcome");
        };
        assert_eq!(
            serde_json::from_str::<SendOutcome>(&sent).unwrap(),
            SendOutcome::Started
        );
        let asked = next_event(&mut events, |event| {
            matches!(event, HostEvent::EngineGate { .. })
        })
        .await;
        let HostEvent::EngineGate { ask, gate, .. } = asked else {
            unreachable!()
        };
        assert!(gate.contains("python3 -c 1"));
        let verdict = json!({ "verdict": "ask" }).to_string();
        engines.verdict(session, ask, &verdict).unwrap();
        let waiting = next_event(&mut events, |event| {
            output_of(event).is_some_and(|(_, output)| is_card(&output, ItemStatus::Waiting))
        })
        .await;
        let (_, EngineOutput::ItemUpserted(card)) = output_of(&waiting).unwrap() else {
            unreachable!()
        };
        let request = card.body.request_id().unwrap().as_str().to_owned();
        clients.remove_sink(7);

        let mut events = watch(&clients, 8);
        let listed = engines.session_info(session).unwrap();
        assert_eq!(listed.open_turn.as_deref(), Some("run-e"));
        assert_eq!(listed.waiting, [request.clone()]);
        assert_eq!(listed.native_session.as_deref(), Some("sess-h"));
        assert_eq!(listed.folder.as_deref(), Some(folder.as_path()));
        let Ok(Reply::Engine(attached)) = engines.attach(8, session, 0) else {
            panic!("an attach answers with the session's place");
        };
        let at = serde_json::from_str::<Value>(&attached).unwrap()["seq"]
            .as_u64()
            .unwrap();
        let mut replayed = Vec::new();
        while replayed.len() < at as usize {
            let event = next_event(&mut events, |event| output_of(event).is_some()).await;
            replayed.push(output_of(&event).unwrap());
        }
        assert_eq!(replayed.first().map(|(seq, _)| *seq), Some(1));
        assert!(replayed
            .iter()
            .any(|(_, output)| is_card(output, ItemStatus::Waiting)));
        let answer =
            json!({ "kind": "approval", "answer": ApprovalDecision::AllowOnce }).to_string();
        let answered = engines.answer(session, request.clone(), &answer, "acct".into());
        answered.unwrap().await.unwrap();
        let again = match engines.answer(session, request, &answer, "acct".into()) {
            Ok(again) => again.await,
            Err(why) => Err(why),
        };
        assert!(again.is_err(), "an answered card can't be answered twice");
        let ended = next_event(&mut events, |event| {
            output_of(event).is_some_and(|(_, output)| matches!(output, EngineOutput::Terminal(_)))
        })
        .await;
        let (_, EngineOutput::Terminal(terminal)) = output_of(&ended).unwrap() else {
            unreachable!()
        };
        assert_eq!(terminal.outcome, TerminalOutcome::Completed);
        let answered = std::fs::read_to_string(folder.join("answered.txt")).unwrap();
        assert!(answered.contains("\"allow\""), "{answered}");
        let logged =
            std::fs::read_to_string(root.path().join("runs/run-e/outputs.ndjson")).unwrap();
        assert!(logged.lines().count() as u64 > at);
        engines.close(session).await.unwrap();
        assert!(engines.list().is_empty());
    });
}

#[test]
fn a_run_the_host_starts_itself_can_be_reviewed_from_another_device() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("answered.txt"), "before\n").unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (engines, _clients) = engines(root.path(), &runtime);
    let mut cursor = engines.log.wait(&folder, None).cursor;
    let _entered = runtime.enter();
    // Nobody owns client 0. It is the host itself.
    let request = OpenRequest {
        session: "remote".into(),
        run_id: "run-r".into(),
        account: "phone".into(),
        spec: spec(&folder),
        wake: false,
    };
    engines.open(0, request).unwrap();
    let input = json!({
        "turn": "run-r", "text": "go", "attachments": [], "sender": "phone",
        "intent": "turn_start",
    });
    let sent = engines
        .send(
            "remote",
            "run-r".into(),
            &input.to_string(),
            "m".into(),
            vec![],
        )
        .unwrap();
    runtime.block_on(sent).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let waiting = loop {
        let info = engines.session_info("remote").unwrap();
        if let Some(request) = info.waiting.first() {
            break request.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the agent never asked"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    let answer = json!({ "kind": "approval", "answer": ApprovalDecision::AllowOnce }).to_string();
    let answered = engines
        .answer("remote", waiting, &answer, "phone".into())
        .unwrap();
    runtime.block_on(answered).unwrap();
    let mut steps: Vec<RunStep> = Vec::new();
    while steps.last().is_none_or(|step| step.item.is_some()) {
        assert!(
            std::time::Instant::now() < deadline,
            "the run's end was never told"
        );
        let news = engines.log.wait(&folder, Some(&cursor));
        cursor = news.cursor;
        steps.extend(news.steps);
    }
    assert!(steps.iter().all(|step| step.run_id == "run-r"));
    let asked = ["answered.txt".to_owned()];
    let files = engines
        .log
        .files(&folder, "run-r", &asked, true)
        .unwrap()
        .unwrap();
    assert_eq!(
        files.files[0].before,
        Before::Text {
            text: "before\n".into()
        }
    );
    assert!(files.changed.contains(&"answered.txt".to_owned()));
}

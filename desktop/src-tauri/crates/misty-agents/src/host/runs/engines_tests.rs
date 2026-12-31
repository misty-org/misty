use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::engine::harness::{RuntimePolicy, Selection};
use crate::engine::approvals::ApprovalDecision;
use crate::engine::items::{ItemBody, ItemStatus};
use crate::engine::modes::MistyMode;
use crate::engine::output::{EngineOutput, TerminalOutcome};
use crate::engine::turn_runner::{Caps, SendOutcome};
use crate::engine::{EngineKind, ThreadId};
use misty_core::project::run_files::Before;
use misty_core::project::run_log::RunStep;
use misty_core::protocol::{ClientKind, ClientMessage, HostClient, HostEvent, Reply, SessionPaths};
use serde_json::{json, Value};

use super::*;
use crate::host::remote::peer::PeerPolicy;
use crate::host::server::{self, Start};

fn own_folder() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    exe.parent().unwrap().to_path_buf()
}

fn policy() -> PeerPolicy {
    PeerPolicy {
        folder: own_folder(),
        agents_exe: own_folder().join("misty-agents-not-this-one"),
        own_exe: own_folder().join("misty-agents-not-this-one"),
    }
}

fn session_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "e-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

const SCRIPT: &str = r#"#!/bin/sh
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
    events: &mut tokio::sync::broadcast::Receiver<HostEvent>,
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
fn the_host_runs_the_adapter_keeps_its_card_waiting_and_a_new_misty_answers_it() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let paths = SessionPaths::new(root.path(), "rel", &session_name()).unwrap();
    let Start::Serving(host, listener, _lock) = server::start(paths.clone(), policy()).unwrap()
    else {
        panic!("a fresh session folder had a host already");
    };
    let serving_host = host.clone();
    let serving = std::thread::spawn(move || serving_host.serve(listener));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let session = "acct\nconv-1".to_owned();
    let card = runtime.block_on(async {
        let first = HostClient::connect(&paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        let mut events = first.events();
        let opened = first
            .request(ClientMessage::EngineOpen {
                session: session.clone(),
                run_id: "run-e".into(),
                account: "acct".into(),
                spec: spec(&folder),
                grants: vec![(folder.clone(), true)],
                wake: false,
            })
            .await
            .unwrap();
        assert!(matches!(opened, Reply::Engine(_)));
        first
            .request(ClientMessage::RunNote {
                run_id: "run-e".into(),
                note: misty_core::protocol::RunNote::McpToken("token-of-run-e".into()),
            })
            .await
            .unwrap();
        let input = json!({
            "turn": "run-e",
            "text": "go",
            "attachments": [],
            "sender": "acct",
            "intent": "turn_start",
        });
        let sent = first
            .request(ClientMessage::EngineSend {
                session: session.clone(),
                run_id: "run-e".into(),
                input: input.to_string(),
                client_message_id: "run-e".into(),
                skills: vec![],
            })
            .await
            .unwrap();
        let Reply::Engine(sent) = sent else {
            panic!("a send answers with its outcome");
        };
        assert_eq!(
            serde_json::from_str::<SendOutcome>(&sent).unwrap(),
            SendOutcome::Started
        );
        let frame = next_event(&mut events, |event| {
            matches!(event, HostEvent::EngineFrame { .. })
        })
        .await;
        let HostEvent::EngineFrame { frame, .. } = frame else {
            unreachable!()
        };
        assert!(frame.contains("\"init\""));
        let asked = next_event(&mut events, |event| {
            matches!(event, HostEvent::EngineGate { .. })
        })
        .await;
        let HostEvent::EngineGate { ask, gate, .. } = asked else {
            unreachable!()
        };
        assert!(gate.contains("python3 -c 1"));
        first
            .request(ClientMessage::EngineVerdict {
                session: session.clone(),
                ask,
                verdict: json!({ "verdict": "ask" }).to_string(),
            })
            .await
            .unwrap();
        let waiting = next_event(&mut events, |event| {
            output_of(event).is_some_and(|(_, output)| is_card(&output, ItemStatus::Waiting))
        })
        .await;
        let (_, EngineOutput::ItemUpserted(card)) = output_of(&waiting).unwrap() else {
            unreachable!()
        };
        drop(events);
        drop(first);
        card
    });
    let request = card.body.request_id().unwrap().as_str().to_owned();
    let started = std::time::Instant::now();
    while host.runs().live_count().1 != 1 {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the run never showed it waits"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(300));
    runtime.block_on(async {
        let second = HostClient::connect(&paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        let mut events = second.events();
        let Reply::Engines(sessions) = second.request(ClientMessage::EngineList).await.unwrap()
        else {
            panic!("the host lists its engine sessions");
        };
        let listed = sessions
            .iter()
            .find(|info| info.session == session)
            .unwrap();
        assert_eq!(listed.open_turn.as_deref(), Some("run-e"));
        assert_eq!(listed.waiting, vec![request.clone()]);
        assert_eq!(listed.native_session.as_deref(), Some("sess-h"));
        assert_eq!(listed.turn_from, 0);
        assert_eq!(listed.folder.as_deref(), Some(folder.as_path()));
        let Reply::McpTokens(tokens) = second.request(ClientMessage::McpTokens).await.unwrap()
        else {
            panic!("the host lists the runs' tool tokens");
        };
        assert!(tokens.contains(&("token-of-run-e".to_owned(), "run-e".to_owned())));
        let attached = second
            .request(ClientMessage::EngineAttach {
                session: session.clone(),
                since: 0,
            })
            .await
            .unwrap();
        let Reply::Engine(attached) = attached else {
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
        let answer = json!({ "kind": "approval", "answer": ApprovalDecision::AllowOnce });
        second
            .request(ClientMessage::EngineAnswer {
                session: session.clone(),
                request: request.clone(),
                answer: answer.to_string(),
                by: "acct".into(),
            })
            .await
            .unwrap();
        let again = second
            .request(ClientMessage::EngineAnswer {
                session: session.clone(),
                request: request.clone(),
                answer: answer.to_string(),
                by: "acct".into(),
            })
            .await;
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
        let logged = std::fs::read_to_string(paths.dir.join("runs/run-e/outputs.ndjson")).unwrap();
        assert!(logged.lines().count() as u64 > at);
        second
            .request(ClientMessage::EngineClose {
                session: session.clone(),
            })
            .await
            .unwrap();
        let Reply::Engines(sessions) = second.request(ClientMessage::EngineList).await.unwrap()
        else {
            panic!("the host lists its engine sessions");
        };
        assert!(sessions.is_empty());
    });
    assert_eq!(host.runs().live_count().1, 0);
    host.request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    serving.join().unwrap();
}

#[test]
fn a_session_no_misty_watches_closes_once_it_has_been_idle() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let paths = SessionPaths::new(root.path(), "rel", &session_name()).unwrap();
    let Start::Serving(host, listener, _lock) = server::start(paths.clone(), policy()).unwrap()
    else {
        panic!("a fresh session folder had a host already");
    };
    let serving_host = host.clone();
    let serving = std::thread::spawn(move || serving_host.serve(listener));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let client = HostClient::connect(&paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        client
            .request(ClientMessage::EngineOpen {
                session: "idle".into(),
                run_id: "run-idle".into(),
                account: "acct".into(),
                spec: spec(&folder),
                grants: vec![],
                wake: false,
            })
            .await
            .unwrap();
    });
    let started = std::time::Instant::now();
    while host.engines().count() > 0 {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "an idle session no Misty watched stayed open"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    host.request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    serving.join().unwrap();
}

#[test]
fn a_run_the_host_starts_itself_can_be_reviewed_from_another_device() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("answered.txt"), "before\n").unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let clients = Arc::new(Clients::default());
    let settings = crate::host::settings::Settings::load(root.path().join("settings.json"));
    let runs = Runs::new(
        Arc::new(crate::host::runs::journal::Journal::new(
            root.path().join("runs"),
        )),
        clients.clone(),
        Arc::new(crate::host::notify::Notices::native(Arc::new(settings))),
        root.path().join("api.sock"),
        None,
    );
    let processes = Processes::new(clients.clone(), runs.clone());
    let engines = Engines::new(clients, runs, processes, runtime.handle().clone());
    let mut cursor = engines.log.wait(&folder, None).cursor;
    let _entered = runtime.enter();
    // Nobody owns client 0. It is the host itself.
    let request = OpenRequest {
        session: "remote".into(),
        run_id: "run-r".into(),
        account: "phone".into(),
        spec: spec(&folder),
        grants: vec![(folder.clone(), true)],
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

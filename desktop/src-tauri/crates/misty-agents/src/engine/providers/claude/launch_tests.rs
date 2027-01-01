use std::io;
use std::path::PathBuf;

use tokio::io::{duplex, AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines};
use tokio::sync::{mpsc, Notify};

use super::*;
use crate::engine::gate::{Gate, GateAsk, GateVerdict};
use crate::engine::harness::{RuntimePolicy, Selection};
use crate::engine::items::InputIntent;
use crate::engine::modes::MistyMode;
use crate::engine::transport::{CommandSpec, ProcessControl, Spawned, Spawner};

const TOKEN: &str = "Bearer run-token-1";

struct Ask;

impl Gate for Ask {
    fn decide(&self, _: GateAsk) -> BoxFuture<'static, GateVerdict> {
        Box::pin(async { GateVerdict::Ask })
    }
}

/// A program that runs until its input closes or it is killed.
struct Running(Arc<Notify>);

impl ProcessControl for Running {
    fn kill(&self) -> BoxFuture<'static, ()> {
        self.0.notify_one();
        Box::pin(async {})
    }

    fn wait(&self) -> BoxFuture<'static, Option<i32>> {
        Box::pin(async { Some(0) })
    }
}

type Started = (CommandSpec, DuplexStream, DuplexStream);

struct Pipe(mpsc::UnboundedSender<Started>);

impl Spawner for Pipe {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let (stdin, reads) = duplex(8192);
        let (stdout, writes) = duplex(8192);
        self.0.send((spec, reads, writes)).unwrap();
        Box::pin(async move {
            Ok(Spawned {
                stdin: Box::new(stdin),
                stdout: Box::new(stdout),
                control: Arc::new(Running(Arc::default())),
            })
        })
    }
}

fn session(mcp: Value) -> (ClaudeSession, mpsc::UnboundedReceiver<Started>) {
    session_in("/workspace".into(), MistyMode::Supervised, mcp)
}

fn session_in(
    folder: PathBuf,
    mode: MistyMode,
    mcp: Value,
) -> (ClaudeSession, mpsc::UnboundedReceiver<Started>) {
    let (sender, started) = mpsc::unbounded_channel();
    let session = ClaudeSession::open(
        Setup::new(Arc::new(Pipe(sender)), Arc::new(Ask)),
        Vec::new(),
        None,
        OpenSession {
            thread: "thread".into(),
            folder,
            extra_dirs: Vec::new(),
            binary: "/tools/claude".into(),
            env: Vec::new(),
            resume: None,
            selection: Selection::default(),
            policy: RuntimePolicy::of(mode, true),
            mcp,
            system: None,
            budget_usd: None,
            args: Vec::new(),
        },
        Arc::new(|_| {}),
    );
    (session, started)
}

fn hello(turn: &str) -> TurnInput {
    TurnInput {
        turn: turn.into(),
        text: "hello".into(),
        attachments: Vec::new(),
        sender: "person".into(),
        intent: InputIntent::TurnStart,
    }
}

fn config_of(spec: &CommandSpec) -> Option<PathBuf> {
    let args = spec.args_text();
    let at = args.iter().position(|arg| arg == "--mcp-config")?;
    Some(PathBuf::from(&args[at + 1]))
}

#[allow(
    clippy::disallowed_methods,
    reason = "checks the file Misty wrote for the program"
)]
#[tokio::test]
async fn the_token_for_misty_s_tools_is_in_a_file_and_never_an_argument() {
    let servers = json!({ "misty": {
        "type": "http",
        "url": "http://127.0.0.1:1/mcp",
        "headers": { "Authorization": TOKEN },
    } });
    let (mut session, mut started) = session(servers.clone());
    session.start_turn(hello("turn-1")).await.unwrap();
    let (spec, _reads, writes) = started.recv().await.unwrap();
    assert!(spec
        .args_text()
        .iter()
        .all(|arg| !arg.contains("run-token")));
    let config = config_of(&spec).unwrap();
    let written: Value = serde_json::from_slice(&std::fs::read(&config).unwrap()).unwrap();
    assert_eq!(written, json!({ "mcpServers": servers }));

    drop(writes);
    while session.running().await {
        tokio::task::yield_now().await;
    }
    assert!(!config.exists());

    // The next message starts it again, with a file of its own.
    let mut second = session.clone();
    second.start_turn(hello("turn-2")).await.unwrap();
    let (spec, _reads, _writes) = started.recv().await.unwrap();
    let again = config_of(&spec).unwrap();
    assert!(again.is_file() && again != config);
}

#[tokio::test]
async fn a_run_without_servers_gets_no_config() {
    let (mut session, mut started) = session(Value::Null);
    session.start_turn(hello("turn-1")).await.unwrap();
    assert!(config_of(&started.recv().await.unwrap().0).is_none());
}

/// What Claude Code hears when it shows a step: every line up to the answer.
async fn heard(
    reads: &mut Lines<BufReader<DuplexStream>>,
    writes: &mut DuplexStream,
    id: &str,
) -> Vec<Value> {
    let step = json!({ "type": "control_request", "request_id": id, "request": {
        "subtype": "hook_callback", "callback_id": "guard", "tool_use_id": id,
        "input": { "tool_name": "Bash", "tool_input": { "command": "ls" } },
    } });
    writes
        .write_all(format!("{step}\n").as_bytes())
        .await
        .unwrap();
    let mut heard = Vec::new();
    loop {
        let line: Value = serde_json::from_str(&reads.next_line().await.unwrap().unwrap()).unwrap();
        let over = line["type"] == "control_response";
        heard.push(line);
        if over {
            return heard;
        }
    }
}

#[cfg(unix)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "makes a throwaway repository"
)]
#[tokio::test]
async fn a_worktree_made_in_the_middle_of_a_turn_is_open_before_the_next_step() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let (repo, outside) = (root.join("repo"), root.join("outside"));
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&repo)
            .status();
        assert!(done.unwrap().success(), "{args:?}");
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "Start"]);

    for (mode, told) in [
        (MistyMode::FullAccess, true),
        (MistyMode::Supervised, false),
    ] {
        let (mut session, mut started) = session_in(repo.clone(), mode, Value::Null);
        session.start_turn(hello("turn-1")).await.unwrap();
        let (_, reads, mut writes) = started.recv().await.unwrap();
        let mut reads = BufReader::new(reads).lines();
        // The person's message.
        reads.next_line().await.unwrap();
        assert_eq!(heard(&mut reads, &mut writes, "before").await.len(), 1);

        git(&["worktree", "add", "-q", ".worktrees/new", "-b", "new"]);
        git(&["worktree", "add", "-q", outside.to_str().unwrap()]);
        let first = heard(&mut reads, &mut writes, "first").await;
        if told {
            assert_eq!(
                first[0]["request"],
                json!({ "subtype": "apply_flag_settings", "settings": {
                    "permissions": { "additionalDirectories": [repo.join(".worktrees/new")] },
                } })
            );
        }
        assert_eq!(first.len(), if told { 2 } else { 1 });
        assert_eq!(heard(&mut reads, &mut writes, "second").await.len(), 1);

        git(&["worktree", "remove", ".worktrees/new"]);
        git(&["worktree", "remove", outside.to_str().unwrap()]);
        git(&["branch", "-q", "-D", "new", "outside"]);
        let gone = heard(&mut reads, &mut writes, "gone").await;
        assert_eq!(gone.len(), if told { 2 } else { 1 });
    }
}

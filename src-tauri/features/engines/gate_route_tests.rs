use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::process::{Child, ChildStdout};
use tokio::sync::Mutex as TokioMutex;

use super::super::registry::{ChildEntry, ProcessRegistry};
use super::*;

struct Echo {
    _child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    registry: Arc<ProcessRegistry>,
}

impl Echo {
    fn new(run_id: &str) -> Self {
        let mut child = tokio::process::Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .expect("cat");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let registry = Arc::new(ProcessRegistry::default());
        registry.insert(
            run_id.to_string(),
            ChildEntry {
                child: None,
                pid: 4_000_000_321,
                run_id: run_id.to_string(),
                killed: Arc::new(AtomicBool::new(false)),
                reader_abort: Arc::new(std::sync::OnceLock::new()),
                stdin: Some(Arc::new(TokioMutex::new(Some(stdin)))),
                questions: Arc::new(Mutex::new(HashMap::new())),
                plans: Arc::new(Mutex::new(HashMap::new())),
            },
        );
        Self {
            _child: child,
            lines: BufReader::new(stdout).lines(),
            registry,
        }
    }

    async fn next(&mut self) -> Value {
        let line = tokio::time::timeout(Duration::from_secs(10), self.lines.next_line())
            .await
            .expect("an answer in time")
            .unwrap()
            .expect("a line");
        serde_json::from_str(&line).unwrap()
    }
}

#[tokio::test]
async fn a_claude_permission_ask_is_answered_on_stdin_and_denied_without_a_gate() {
    let mut echo = Echo::new("gate-run-control");
    answer_control_permission(
        Arc::clone(&echo.registry),
        "gate-run-control".into(),
        "req-7".into(),
        "Bash".into(),
        json!({ "command": "ls" }),
    );
    let frame = echo.next().await;
    assert_eq!(frame["type"], "control_response");
    assert_eq!(frame["response"]["subtype"], "success");
    assert_eq!(frame["response"]["request_id"], "req-7");
    assert_eq!(frame["response"]["response"]["behavior"], "deny");
    assert_eq!(
        frame["response"]["response"]["message"],
        "Misty can't approve this right now."
    );
}

#[tokio::test]
async fn an_acp_permission_ask_picks_the_engine_s_reject_option() {
    let mut echo = Echo::new("gate-run-acp");
    answer_acp_permission(
        Arc::clone(&echo.registry),
        "gate-run-acp".into(),
        json!(41),
        json!({
            "toolCall": { "title": "Run", "rawInput": { "command": "rm -rf /" } },
            "options": [
                { "optionId": "yes", "kind": "allow_once" },
                { "optionId": "never", "kind": "reject_always" },
            ],
        }),
    );
    let frame = echo.next().await;
    assert_eq!(frame["jsonrpc"], "2.0");
    assert_eq!(frame["id"], 41);
    assert_eq!(frame["result"]["outcome"]["outcome"], "selected");
    assert_eq!(frame["result"]["outcome"]["optionId"], "never");
}

fn gate(registry: &Arc<ProcessRegistry>, run_id: &str, bypass: bool) -> AcpGate {
    AcpGate {
        registry: Arc::clone(registry),
        run_id: run_id.into(),
        bypass,
    }
}

#[tokio::test]
async fn a_gated_write_is_asked_first_and_never_reaches_the_disk_when_denied() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().canonicalize().unwrap();
    let target = workspace.join("note.txt");
    let mut echo = Echo::new("gate-run-write");
    let params = json!({ "path": target, "content": "hello" });
    let gated = gate(&echo.registry, "gate-run-write", false);
    assert!(
        acp_agent_request(
            Some(&gated),
            &workspace,
            &json!(5),
            "fs/write_text_file",
            &params
        )
        .is_none(),
        "the answer goes out once the gate decides"
    );
    let frame = echo.next().await;
    assert_eq!(frame["id"], 5);
    assert_eq!(frame["error"]["code"], -32000);
    assert_eq!(
        frame["error"]["message"],
        "Misty can't approve this right now."
    );
    assert!(!target.exists());

    assert!(acp_agent_request(
        Some(&gated),
        &workspace,
        &json!(6),
        "session/request_permission",
        &json!({ "options": [{ "optionId": "no", "kind": "reject_once" }] }),
    )
    .is_none());
    assert_eq!(echo.next().await["result"]["outcome"]["optionId"], "no");
}

#[tokio::test]
async fn without_a_gate_or_in_bypass_the_session_answers_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().canonicalize().unwrap();
    let target = workspace.join("note.txt");
    let params = json!({ "path": target, "content": "hello" });
    let registry = Arc::new(ProcessRegistry::default());
    let bypass = gate(&registry, "gate-run-bypass", true);
    let answer = acp_agent_request(
        Some(&bypass),
        &workspace,
        &json!(1),
        "fs/write_text_file",
        &params,
    )
    .expect("answered in place");
    assert_eq!(answer["id"], 1);
    assert!(answer.get("error").is_none(), "{answer}");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "hello");

    let read = acp_agent_request(
        None,
        &workspace,
        &json!(2),
        "fs/read_text_file",
        &json!({ "path": target }),
    )
    .unwrap();
    assert_eq!(read["result"]["content"], "hello");

    let gated = gate(&registry, "gate-run-bypass", false);
    let read = acp_agent_request(
        Some(&gated),
        &workspace,
        &json!(3),
        "fs/read_text_file",
        &json!({ "path": target }),
    )
    .expect("reads are never asked");
    assert_eq!(read["result"]["content"], "hello");
    let unknown =
        acp_agent_request(Some(&gated), &workspace, &json!(4), "x/y", &json!({})).unwrap();
    assert!(unknown.get("error").is_some());
}

#[test]
fn acp_servers_carry_commands_always_and_urls_only_where_the_engine_takes_them() {
    let mut req = super::super::SendRequest::for_test("/w", "hi");
    assert_eq!(acp_mcp_servers(&req, &json!({})), json!([]));
    req.mcp_servers = Some(json!({
        "local": { "command": "node", "args": ["s.js"], "env": { "K": "v" } },
        "web": { "type": "http", "url": "http://127.0.0.1:1/mcp",
                 "headers": { "Authorization": "Bearer t" } },
        "stream": { "type": "sse", "url": "http://127.0.0.1:2/sse" },
        "broken": { "type": "http" },
    }));
    let names = |list: &Value| -> Vec<String> {
        let mut names: Vec<String> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|server| server["name"].as_str().unwrap().to_string())
            .collect();
        names.sort();
        names
    };
    let bare = acp_mcp_servers(&req, &json!({}));
    assert_eq!(names(&bare), ["local"]);
    assert_eq!(bare[0]["command"], "node");
    assert_eq!(bare[0]["args"], json!(["s.js"]));
    assert_eq!(bare[0]["env"], json!([{ "name": "K", "value": "v" }]));

    let http = json!({ "agentCapabilities": { "mcpCapabilities": { "http": true } } });
    let list = acp_mcp_servers(&req, &http);
    assert_eq!(names(&list), ["local", "web"]);
    let web = list
        .as_array()
        .unwrap()
        .iter()
        .find(|server| server["name"] == "web")
        .unwrap();
    assert_eq!(web["type"], "http");
    assert_eq!(
        web["headers"],
        json!([{ "name": "Authorization", "value": "Bearer t" }])
    );

    let both = json!({ "agentCapabilities": { "mcpCapabilities": { "http": true, "sse": true } } });
    assert_eq!(
        names(&acp_mcp_servers(&req, &both)),
        ["local", "stream", "web"]
    );
}

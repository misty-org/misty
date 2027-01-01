// Many agents start out acting alone. These check that Misty turns that off before the first prompt.
use super::*;
use crate::engine::gate::AskEverything;
use crate::engine::harness::{EngineSession, Selection};
use crate::engine::items::InputIntent;
use crate::engine::modes::MistyMode;
use crate::engine::transport::CommandSpec;
use crate::engine::transport::{ProcessControl, Spawned, Spawner};
use std::ffi::OsString;
use std::io;
use tokio::io::{duplex, AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::mpsc;

// An ACP exchange over memory pipes. No subprocess, network or home folder.
type Wire = BufReader<DuplexStream>;
struct Pipe(mpsc::UnboundedSender<(CommandSpec, Wire)>);
struct Control;

impl ProcessControl for Control {
    fn kill(&self) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }
    fn wait(&self) -> BoxFuture<'static, Option<i32>> {
        Box::pin(async { Some(0) })
    }
}

impl Spawner for Pipe {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let (client, server) = duplex(8192);
        let (stdout, stdin) = tokio::io::split(client);
        self.0.send((spec, BufReader::new(server))).unwrap();
        Box::pin(async move {
            Ok(Spawned {
                stdin: Box::new(stdin),
                stdout: Box::new(stdout),
                control: Arc::new(Control),
            })
        })
    }
}

/// Starts one supervised turn and returns what the agent was asked, up to the first prompt.
async fn asked(flavor: AcpFlavor, opened: Value) -> (Result<(), AdapterError>, Vec<Value>) {
    let (started, seen, _) = launched(flavor, opened, MistyMode::Supervised, Vec::new()).await;
    (started, seen)
}

type Env = Vec<(OsString, OsString)>;
type Launched = (Result<(), AdapterError>, Vec<Value>, Option<CommandSpec>);

async fn launched(flavor: AcpFlavor, opened: Value, mode: MistyMode, env: Env) -> Launched {
    let spawned = Arc::new(Mutex::new(None));
    let (sender, mut wires) = mpsc::unbounded_channel();
    let setup = Setup::new(Arc::new(Pipe(sender)), Arc::new(AskEverything));
    let mut session = AcpSession::open(
        setup,
        flavor,
        OpenSession {
            thread: "thread".into(),
            folder: "/workspace".into(),
            extra_dirs: Vec::new(),
            binary: "/tools/agent".into(),
            env,
            resume: None,
            selection: Selection::default(),
            policy: RuntimePolicy::of(mode, true),
            mcp: Value::Null,
            system: None,
            budget_usd: None,
            args: Vec::new(),
        },
        Arc::new(|_| {}),
    );
    let turn = TurnInput {
        turn: "turn".into(),
        text: "hello".into(),
        attachments: Vec::new(),
        sender: "person".into(),
        intent: InputIntent::TurnStart,
    };
    let agent = async {
        let (spec, mut wire) = wires.recv().await.unwrap();
        *lock(&spawned) = Some(spec);
        let mut options = opened["configOptions"].clone();
        let mut seen = Vec::new();
        loop {
            let mut text = String::new();
            wire.read_line(&mut text).await.unwrap();
            let frame: Value = serde_json::from_str(&text).unwrap();
            let method = frame["method"].as_str().unwrap_or_default().to_owned();
            seen.push(frame.clone());
            if method == "session/prompt" {
                return seen;
            }
            let result = match method.as_str() {
                "initialize" => json!({ "protocolVersion": 1, "agentCapabilities": {} }),
                "session/new" => opened.clone(),
                "session/set_config_option" => {
                    let set = &frame["params"];
                    for option in options.as_array_mut().into_iter().flatten() {
                        if option["id"] == set["configId"] {
                            option["currentValue"] = set["value"].clone();
                        }
                    }
                    json!({ "configOptions": options })
                }
                _ => json!({}),
            };
            let reply = json!({ "jsonrpc": "2.0", "id": frame["id"], "result": result });
            wire.get_mut()
                .write_all(format!("{reply}\n").as_bytes())
                .await
                .unwrap();
        }
    };
    tokio::pin!(agent);
    let start = session.start_turn(turn);
    tokio::pin!(start);
    let work = async {
        tokio::select! {
            started = &mut start => match started {
                Ok(_) => (Ok(()), agent.await),
                Err(error) => (Err(error), Vec::new()),
            },
            seen = &mut agent => (Ok(()), seen),
        }
    };
    let (started, seen) = tokio::time::timeout(Duration::from_secs(4), work)
        .await
        .unwrap();
    let spec = lock(&spawned).take();
    (started, seen, spec)
}

fn sent<'a>(seen: &'a [Value], method: &str) -> &'a Value {
    let frame = seen.iter().find(|frame| frame["method"] == method);
    &frame.unwrap_or_else(|| panic!("{method} was not sent"))["params"]
}

#[tokio::test]
async fn fx_is_told_to_ask_even_when_it_already_says_so() {
    let modes =
        json!({ "currentModeId": "ask", "availableModes": [{ "id": "ask" }, { "id": "auto" }] });
    let (started, seen) = asked(AcpFlavor::Fx, json!({ "sessionId": "s", "modes": modes })).await;
    started.unwrap();
    assert_eq!(sent(&seen, "session/set_mode")["modeId"], "ask");
}

#[tokio::test]
async fn fx_without_an_asking_mode_never_gets_a_prompt() {
    let (started, _) = asked(AcpFlavor::Fx, json!({ "sessionId": "s" })).await;
    assert!(started.is_err());
}

#[tokio::test]
async fn kiro_has_autopilot_switched_off() {
    let options = json!([{ "id": "autopilot", "currentValue": "on" }]);
    let opened = json!({ "sessionId": "s", "configOptions": options });
    let (started, seen) = asked(AcpFlavor::Kiro, opened).await;
    started.unwrap();
    let option = sent(&seen, "session/set_config_option");
    assert_eq!(option["configId"], "autopilot");
    assert_eq!(option["value"], "off");
}

/// A session whose mode setting starts on the most trusting value, with the choices in a group.
fn trusting(values: &[&str]) -> Value {
    let choices: Vec<Value> = values.iter().map(|id| json!({ "value": id })).collect();
    let mode = json!({
        "id": "mode",
        "category": "mode",
        "currentValue": values[values.len() - 1],
        "options": [{ "group": "all", "options": choices }],
    });
    json!({ "sessionId": "s", "configOptions": [mode] })
}

const BY_SETTING: [(AcpFlavor, &[&str]); 8] = [
    (AcpFlavor::Droid, &["normal", "auto-medium", "auto-high"]),
    (AcpFlavor::QwenCode, &["default", "auto", "yolo"]),
    (AcpFlavor::Kimi, &["default", "yolo", "auto"]),
    (AcpFlavor::Goose, &["approve", "smart_approve", "auto"]),
    (AcpFlavor::Codebuddy, &["default", "auto", "fullAccess"]),
    (AcpFlavor::Devin, &["ask", "accept-edits", "bypass"]),
    (AcpFlavor::Hermes, &["ask", "session"]),
    (AcpFlavor::Qoder, &["default", "auto", "yolo"]),
];

#[tokio::test]
async fn an_agent_with_a_setting_is_put_in_its_asking_mode() {
    for (flavor, values) in BY_SETTING {
        let (started, seen) = asked(flavor, trusting(values)).await;
        started.unwrap_or_else(|error| panic!("{flavor:?}: {error:?}"));
        assert_eq!(sent(&seen, "session/set_config_option")["value"], values[0]);

        let full = launched(flavor, trusting(values), MistyMode::FullAccess, Vec::new()).await;
        full.0.unwrap();
        let last = values[values.len() - 1];
        assert_eq!(sent(&full.1, "session/set_config_option")["value"], last);
    }
}

#[tokio::test]
async fn an_agent_that_cant_be_made_to_ask_never_gets_a_prompt() {
    for (flavor, _) in BY_SETTING {
        for opened in [json!({ "sessionId": "s" }), trusting(&["something-else"])] {
            let (started, _) = asked(flavor, opened).await;
            assert!(started.is_err(), "{flavor:?}");
        }
    }
}

/// The modes these list, starting on the one each really starts on.
const BY_MODE: [(AcpFlavor, &str, &[&str]); 5] = [
    (
        AcpFlavor::MistralVibe,
        "accept-edits",
        &["ask", "accept-edits", "auto-approve"],
    ),
    (AcpFlavor::Ante, "auto", &["strict", "auto", "yolo"]),
    (
        AcpFlavor::CommandCode,
        "default",
        &["default", "auto-accept", "plan", "bypass"],
    ),
    (AcpFlavor::Autohand, "default", &["default", "plan", "yolo"]),
    (AcpFlavor::Crush, "yolo", &["normal", "sysadmin", "yolo"]),
];

#[tokio::test]
async fn an_agent_with_modes_is_put_in_its_asking_one() {
    for (flavor, current, ids) in BY_MODE {
        let listed: Vec<Value> = ids.iter().map(|id| json!({ "id": id })).collect();
        let modes = json!({ "currentModeId": current, "availableModes": listed });
        let opened = json!({ "sessionId": "s", "modes": modes });
        let (started, seen) = asked(flavor, opened.clone()).await;
        started.unwrap_or_else(|error| panic!("{flavor:?}: {error:?}"));
        assert_eq!(sent(&seen, "session/set_mode")["modeId"], ids[0]);

        let full = launched(flavor, opened, MistyMode::FullAccess, Vec::new()).await;
        full.0.unwrap();
        let last = ids[ids.len() - 1];
        assert_eq!(sent(&full.1, "session/set_mode")["modeId"], last);

        let (started, _) = asked(flavor, json!({ "sessionId": "s" })).await;
        assert!(
            started.is_err(),
            "{flavor:?} may not start without its asking mode"
        );
    }
}

#[tokio::test]
async fn minimax_asks_by_its_own_setting_and_not_by_its_mode() {
    let choices =
        json!([{ "value": "default" }, { "value": "auto" }, { "value": "bypassPermissions" }]);
    let opened = json!({
        "sessionId": "s",
        "modes": { "currentModeId": "default", "availableModes": [{ "id": "default" }, { "id": "plan" }] },
        "configOptions": [{ "id": "permissionMode", "currentValue": "auto", "options": choices }],
    });
    let (started, seen) = asked(AcpFlavor::MiniMaxCode, opened).await;
    started.unwrap();
    let set = sent(&seen, "session/set_config_option");
    assert_eq!(
        (&set["configId"], &set["value"]),
        (&json!("permissionMode"), &json!("default"))
    );
}

#[tokio::test]
async fn copilot_stops_allowing_everything_and_leaves_autopilot() {
    let agent = "https://agentclientprotocol.com/protocol/session-modes#agent";
    let options = json!([
        { "id": "allow_all", "category": "permissions", "currentValue": "on",
          "options": [{ "value": "off" }, { "value": "auto" }, { "value": "on" }] },
        { "id": "mode", "category": "mode", "currentValue": "autopilot",
          "options": [{ "value": agent }, { "value": "autopilot" }] },
    ]);
    let opened = json!({ "sessionId": "s", "configOptions": options });
    let env = vec![("COPILOT_ALLOW_ALL".into(), "true".into())];
    let (started, seen, spec) =
        launched(AcpFlavor::Copilot, opened, MistyMode::Supervised, env).await;
    started.unwrap();
    let set: Vec<(&Value, &Value)> = seen
        .iter()
        .filter(|frame| frame["method"] == "session/set_config_option")
        .map(|frame| (&frame["params"]["configId"], &frame["params"]["value"]))
        .collect();
    assert_eq!(
        set,
        [
            (&json!("allow_all"), &json!("off")),
            (&json!("mode"), &json!(agent))
        ]
    );
    assert!(spec.unwrap().env.is_empty());
}

#[tokio::test]
async fn agents_without_a_setting_are_started_asking() {
    let args = |spec: &CommandSpec| {
        let args: Vec<&str> = spec.args.iter().filter_map(|arg| arg.to_str()).collect();
        args.join(" ")
    };
    for (flavor, asking, trusting) in [
        (
            AcpFlavor::Omp,
            "acp --approval-mode always-ask",
            "acp --approval-mode yolo",
        ),
        (
            AcpFlavor::Cline,
            "--acp --auto-approve false",
            "--acp --auto-approve true",
        ),
        (
            AcpFlavor::QoderCn,
            "--acp --permission-mode default",
            "--acp --permission-mode bypass_permissions",
        ),
        (
            AcpFlavor::Auggie,
            "--acp --permission bash:ask-user --permission edit:ask-user --permission write:ask-user --permission web-fetch:ask-user",
            "--acp",
        ),
        (AcpFlavor::Dsh, "--profile acp", "--profile acp"),
    ] {
        for (mode, wanted) in [
            (MistyMode::Supervised, asking),
            (MistyMode::AcceptEdits, asking),
            (MistyMode::FullAccess, trusting),
        ] {
            let opened = json!({ "sessionId": "s" });
            let (started, _, spec) = launched(flavor, opened, mode, Vec::new()).await;
            started.unwrap();
            assert_eq!(args(&spec.unwrap()), wanted, "{flavor:?} {mode:?}");
        }
    }
}

#[tokio::test]
async fn agents_that_read_a_config_are_told_to_ask_in_it() {
    let kept = r#"{"model":"mine","permission":{"bash":{"*":"allow","rm *":"deny"}}}"#;
    for (flavor, prefix, agent) in [
        (AcpFlavor::OpenCode, "OPENCODE", "build"),
        (AcpFlavor::Kilo, "KILO", "code"),
        (AcpFlavor::MimoCode, "MIMOCODE", "build"),
    ] {
        let env = vec![
            (format!("{prefix}_CONFIG_CONTENT").into(), kept.into()),
            (format!("{prefix}_PERMISSION").into(), "{}".into()),
        ];
        let opened = json!({ "sessionId": "s" });
        let (started, _, spec) = launched(flavor, opened, MistyMode::Supervised, env).await;
        started.unwrap();
        let env = spec.unwrap().env;
        let named = |name: String| env.iter().find(|(key, _)| key.to_str() == Some(&name));
        assert!(named(format!("{prefix}_PERMISSION")).is_none());
        let config = &named(format!("{prefix}_CONFIG_CONTENT")).unwrap().1;
        let config: Value = serde_json::from_str(config.to_str().unwrap()).unwrap();
        assert_eq!(config["model"], "mine");
        assert_eq!(config["permission"]["bash"]["*"], "ask");
        assert_eq!(config["permission"]["bash"]["rm *"], "deny");
        assert_eq!(config["agent"][agent]["permission"]["edit"]["*"], "ask");
        assert_eq!(config["permission"]["*_*"], "ask");
    }
}

#[test]
fn the_chosen_mode_answers_only_for_what_it_covers() {
    let roots = [PathBuf::from("/workspace")];
    let edit = |path: &str| json!({ "kind": "edit", "rawInput": { "path": path } });
    let command = json!({ "kind": "execute", "rawInput": { "command": "ls" } });
    let answer = |call: &Value, mode| client_policy::verdict_by_mode(call, &roots, mode);
    let inside = edit("/workspace/a.txt");
    assert_eq!(answer(&inside, MistyMode::AcceptEdits), GateVerdict::Allow);
    assert_eq!(answer(&inside, MistyMode::Supervised), GateVerdict::Ask);
    for call in [
        &edit("/elsewhere/a.txt"),
        &edit("/workspace/../b.txt"),
        &command,
    ] {
        assert_eq!(answer(call, MistyMode::AcceptEdits), GateVerdict::Ask);
        assert_eq!(answer(call, MistyMode::FullAccess), GateVerdict::Allow);
    }
}

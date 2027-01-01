use misty_core::protocol::{ProcessExit, RunState};

use super::*;
use crate::host::clients::Clients;
use crate::host::notify::Notices;
use crate::host::runs::journal::Journal;
use crate::host::settings::Settings;

struct Fixture {
    runs: Arc<Runs>,
    socket: std::path::PathBuf,
    _root: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let journal = Arc::new(Journal::new(root.path().join("runs")));
    journal.load().unwrap();
    let settings = Arc::new(Settings::load(root.path().join("settings.json")));
    let socket = root.path().join("api.sock");
    let runs = Runs::new(
        journal,
        Arc::new(Clients::default()),
        Arc::new(Notices::new(settings, Arc::new(|_, _| {}))),
        socket.clone(),
        Some(root.path().join("bin")),
    );
    Api::new(runs.clone()).bind(&socket).unwrap();
    Fixture {
        runs,
        socket,
        _root: root,
    }
}

fn token_of(env: &[(String, String)]) -> String {
    env.iter()
        .find(|(name, _)| name == TOKEN_ENV)
        .map(|(_, token)| token.clone())
        .unwrap()
}

fn code_of(fixture: &Fixture, token: &str, method: &str, params: Value) -> String {
    let mut stream = ipc::connect_local_stream(&fixture.socket).unwrap();
    let request = json!({ "id": 7, "token": token, "method": method, "params": params });
    writeln!(stream, "{request}").unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    let answer: Value = serde_json::from_str(&line).unwrap();
    assert!(answer["result"].is_null(), "{method}: {answer}");
    answer["error"]["code"].as_str().unwrap().to_owned()
}

/// What a command gets while Misty is still starting, so its pass was good.
const GOOD_PASS: &str = "too_soon";

#[test]
fn a_run_gets_its_socket_its_token_and_misty_on_its_path() {
    let fixture = fixture();
    let env = fixture
        .runs
        .api_env("r1", "acct", Some("/usr/bin"), "")
        .unwrap();
    let value = |name: &str| {
        env.iter()
            .find(|(have, _)| have == name)
            .map(|(_, value)| value.clone())
            .unwrap()
    };
    assert_eq!(value(SOCKET_ENV), fixture.socket.to_string_lossy());
    assert!(value(TOKEN_ENV).len() >= 32);
    assert!(value("PATH").ends_with("/usr/bin"));
    assert!(value("PATH").starts_with(&*fixture._root.path().join("bin").to_string_lossy()));
    let again = fixture.runs.api_env("r1", "acct", None, "").unwrap();
    assert_eq!(token_of(&again), token_of(&env));
}

#[test]
fn a_finished_runs_token_stops_working() {
    let fixture = fixture();
    let token = token_of(&fixture.runs.api_env("f1", "acct", None, "").unwrap());
    let journal = fixture.runs.journal().open("f1", "acct").unwrap();
    journal.process_started("k-f1", 0, false, "claude");
    assert_eq!(code_of(&fixture, &token, "command", json!({})), GOOD_PASS);
    let meta = journal.process_exited(
        0,
        ProcessExit {
            code: Some(0),
            signal: None,
        },
    );
    fixture.runs.changed(RunState::Running, &meta);
    assert_eq!(
        code_of(&fixture, &token, "command", json!({})),
        "not_allowed"
    );
}

/// This test runs in nobody's shell.
#[test]
fn a_command_without_a_pass_needs_the_person_at_their_own_terminal() {
    let fixture = fixture();
    let typed = json!({ "words": ["spaces", "list"] });
    let mut stream = ipc::connect_local_stream(&fixture.socket).unwrap();
    writeln!(
        stream,
        "{}",
        json!({ "id": 1, "method": "person", "params": typed })
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    let answer: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(answer["error"]["code"], "not_allowed");
    // A run's pass never opens the person's door.
    let agent = token_of(&fixture.runs.api_env("r1", "acct", None, "tools").unwrap());
    assert_eq!(code_of(&fixture, &agent, "person", typed), "unknown_method");
}

/// The person's shells run outside an agent's sandbox, so no agent's pass may list, read, watch or type in them.
#[test]
fn no_agents_pass_reaches_a_terminal() {
    let fixture = fixture();
    let agent = token_of(&fixture.runs.api_env("r1", "acct", None, "tools").unwrap());
    let bot = token_of(&fixture.runs.api_env_for_bot("b1", "acct", None).unwrap());
    for token in [&agent, &bot] {
        assert_eq!(code_of(&fixture, token, "command", json!({})), GOOD_PASS);
        for method in [
            "terminal.list",
            "terminal.spawn",
            "terminal.split",
            "terminal.prompt",
            "terminal.read",
            "terminal.wait",
            "terminal.close",
            "terminal.resize",
            "terminal.label",
            "terminal.resume",
            "status.report",
            "events.subscribe",
        ] {
            let asked = json!({ "id": "theirs", "text": "ls", "folder": "/" });
            assert_eq!(
                code_of(&fixture, token, method, asked),
                "unknown_method",
                "{method}"
            );
        }
    }
    assert_eq!(
        code_of(&fixture, "not-a-token-at-all", "command", json!({})),
        "not_allowed"
    );
}

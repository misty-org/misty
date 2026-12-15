use std::io::{BufRead, BufReader, Write};
use std::sync::Mutex;

use protocol::{ProcessExit, RunNote, ThreadRef};

use super::*;
use crate::clients::Clients;
use crate::journal::Journal;
use crate::notify::{Notice, Notices};
use crate::settings::Settings;

struct Fixture {
    runs: Arc<Runs>,
    clients: Arc<Clients>,
    socket: std::path::PathBuf,
    notices: Arc<Mutex<Vec<Notice>>>,
    _runtime: tokio::runtime::Runtime,
    _root: tempfile::TempDir,
}

fn thread(space: &str, thread: &str) -> ThreadRef {
    ThreadRef {
        space: space.into(),
        channel: "c1".into(),
        thread: thread.into(),
    }
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let journal = Arc::new(Journal::new(root.path().join("runs")));
    journal.load().unwrap();
    let settings = Arc::new(Settings::load(root.path().join("settings.json")));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let into = seen.clone();
    let notices = Arc::new(Notices::new(
        settings,
        Arc::new(move |notice, _| into.lock().unwrap().push(notice)),
    ));
    let socket = root.path().join("api.sock");
    let clients = Arc::new(Clients::default());
    let runs = Runs::new(
        journal,
        clients.clone(),
        notices,
        socket.clone(),
        Some(root.path().join("bin")),
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    Api::new(runs.clone(), Arc::default(), runtime.handle().clone())
        .bind(&socket)
        .unwrap();
    Fixture {
        runs,
        clients,
        socket,
        notices: seen,
        _runtime: runtime,
        _root: root,
    }
}

fn start(fixture: &Fixture, run_id: &str, account: &str, place: ThreadRef) -> String {
    let env = fixture
        .runs
        .api_env(run_id, account, Some(&place), &[], Some("/usr/bin"));
    let journal = fixture
        .runs
        .journal()
        .open(run_id, account, Some(place))
        .unwrap();
    journal.process_started(&format!("k-{run_id}"), 0, false, "claude");
    fixture
        .runs
        .note(run_id, RunNote::Agent(format!("Agent {run_id}")))
        .unwrap();
    env.into_iter()
        .find(|(name, _)| name == TOKEN_ENV)
        .map(|(_, token)| token)
        .unwrap()
}

fn ask(fixture: &Fixture, token: &str, method: &str, params: Value) -> Value {
    let mut stream = ipc::connect_local_stream(&fixture.socket).unwrap();
    let request = json!({ "id": 7, "token": token, "method": method, "params": params });
    writeln!(stream, "{request}").unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

#[test]
fn a_run_gets_its_socket_its_token_and_misty_on_its_path() {
    let fixture = fixture();
    let env = fixture.runs.api_env(
        "r1",
        "acct",
        Some(&thread("s1", "t1")),
        &[],
        Some("/usr/bin"),
    );
    let value = |name: &str| {
        env.iter()
            .find(|(have, _)| have == name)
            .map(|(_, value)| value.clone())
            .unwrap()
    };
    assert_eq!(value(SOCKET_ENV), fixture.socket.to_string_lossy());
    assert!(value(TOKEN_ENV).len() >= 32);
    assert!(value("PATH").ends_with(":/usr/bin"));
    assert!(value("PATH").starts_with(&*fixture._root.path().join("bin").to_string_lossy()));
    let again = fixture.runs.api_env("r1", "acct", None, &[], None);
    assert_eq!(
        again.iter().find(|(name, _)| name == TOKEN_ENV),
        env.iter().find(|(name, _)| name == TOKEN_ENV)
    );
}

#[test]
fn an_agent_sees_only_the_runs_of_its_own_space_and_account() {
    let fixture = fixture();
    let mine = start(&fixture, "r1", "acct", thread("s1", "t1"));
    start(&fixture, "r2", "acct", thread("s1", "t2"));
    start(&fixture, "r3", "acct", thread("s2", "t3"));
    start(&fixture, "r4", "other", thread("s1", "t4"));
    let answer = ask(&fixture, &mine, "agent.list", json!({}));
    let mut ids: Vec<&str> = answer["result"]["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|agent| agent["run_id"].as_str().unwrap())
        .collect();
    ids.sort();
    assert_eq!(ids, ["r1", "r2"]);
    assert_eq!(answer["id"], 7);
    let refused = ask(&fixture, "not-a-token-at-all", "agent.list", json!({}));
    assert_eq!(refused["error"]["code"], "not_allowed");
    let hidden = ask(&fixture, &mine, "agent.wait", json!({ "run_id": "r3" }));
    assert_eq!(hidden["error"]["code"], "not_found");
    let prompt = ask(&fixture, &mine, "agent.prompt", json!({}));
    assert_eq!(prompt["error"]["code"], "bad_request");
    let unknown = ask(&fixture, &mine, "terminal.open", json!({}));
    assert_eq!(unknown["error"]["code"], "unknown_method");
}

#[test]
fn waiting_for_another_agent_returns_when_it_finishes() {
    let fixture = fixture();
    let mine = start(&fixture, "w1", "acct", thread("s1", "t1"));
    start(&fixture, "w2", "acct", thread("s1", "t2"));
    let runs = fixture.runs.clone();
    let finisher = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let journal = runs.journal().get("w2").unwrap();
        let before = journal.meta().state;
        let meta = journal.process_exited(
            0,
            ProcessExit {
                code: Some(0),
                signal: None,
            },
        );
        runs.changed(before, &meta);
    });
    let answer = ask(
        &fixture,
        &mine,
        "agent.wait",
        json!({ "run_id": "w2", "until": "done" }),
    );
    finisher.join().unwrap();
    assert_eq!(answer["result"]["state"], "done");
    assert_eq!(answer["result"]["timed_out"], false);
    let short = ask(
        &fixture,
        &mine,
        "agent.wait",
        json!({ "run_id": "w1", "until": "waiting", "timeout_ms": 50 }),
    );
    assert_eq!(short["result"]["timed_out"], true);
    assert_eq!(
        fixture.notices.lock().unwrap()[0].title,
        "Agent w2 finished"
    );
}

#[test]
fn a_finished_runs_token_stops_working() {
    let fixture = fixture();
    let token = start(&fixture, "f1", "acct", thread("s1", "t1"));
    assert_eq!(
        ask(&fixture, &token, "ping", json!({}))["result"]["pong"],
        true
    );
    let journal = fixture.runs.journal().get("f1").unwrap();
    let before = journal.meta().state;
    let meta = journal.process_exited(
        0,
        ProcessExit {
            code: Some(0),
            signal: None,
        },
    );
    fixture.runs.changed(before, &meta);
    assert_eq!(
        ask(&fixture, &token, "ping", json!({}))["error"]["code"],
        "not_allowed"
    );
}

#[test]
fn an_agent_may_show_a_notice_now_and_then() {
    let fixture = fixture();
    let token = start(&fixture, "n1", "acct", thread("s1", "t1"));
    let shown = ask(
        &fixture,
        &token,
        "notification.show",
        json!({ "title": "Tests pass", "body": "All 40" }),
    );
    assert_eq!(shown["result"]["shown"], true);
    let again = ask(
        &fixture,
        &token,
        "notification.show",
        json!({ "title": "Again" }),
    );
    assert_eq!(again["error"]["code"], "too_soon");
    let notices = fixture.notices.lock().unwrap();
    let notice = notices
        .iter()
        .find(|notice| notice.title == "Agent n1: Tests pass")
        .unwrap();
    assert_eq!(
        notice.route.as_deref(),
        Some("/spaces/s1/chat?conversation=c1&thread=t1")
    );
}

#[test]
fn a_subscriber_hears_its_spaces_agents_change() {
    let fixture = fixture();
    let token = start(&fixture, "e1", "acct", thread("s1", "t1"));
    start(&fixture, "e2", "acct", thread("s1", "t2"));
    start(&fixture, "e3", "acct", thread("s2", "t3"));
    let mut stream = ipc::connect_local_stream(&fixture.socket).unwrap();
    writeln!(
        stream,
        "{}",
        json!({ "id": 1, "token": token, "method": "events.subscribe" })
    )
    .unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&line).unwrap()["result"]["subscribed"],
        true
    );
    for run in ["e3", "e2"] {
        fixture.runs.note(run, RunNote::Waiting(true)).unwrap();
    }
    line.clear();
    reader.read_line(&mut line).unwrap();
    let event: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(event["run_id"], "e2");
    assert_eq!(event["state"], "waiting");
}

#[test]
fn an_agent_reads_another_agents_output_as_it_comes_and_learns_when_it_ends() {
    let fixture = fixture();
    let mine = start(&fixture, "o1", "acct", thread("s1", "t1"));
    start(&fixture, "o2", "acct", thread("s1", "t2"));
    start(&fixture, "o3", "acct", thread("s2", "t3"));
    let journal = fixture.runs.journal().get("o2").unwrap();
    journal.write(0, protocol::Stream::Stdout, b"hello ");
    let first = ask(&fixture, &mine, "output.wait", json!({ "run_id": "o2" }));
    assert_eq!(first["result"]["text"], "hello ");
    assert_eq!(first["result"]["next"], 6);
    assert_eq!(first["result"]["ended"], false);
    let writer = journal.clone();
    let later = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        writer.write(0, protocol::Stream::Stdout, b"world");
    });
    let second = ask(
        &fixture,
        &mine,
        "output.wait",
        json!({ "run_id": "o2", "from": 6, "timeout_ms": 5000 }),
    );
    later.join().unwrap();
    assert_eq!(second["result"]["text"], "world");
    assert_eq!(second["result"]["next"], 11);
    let quiet = ask(
        &fixture,
        &mine,
        "output.wait",
        json!({ "run_id": "o2", "from": 11, "timeout_ms": 50 }),
    );
    assert_eq!(quiet["result"]["timed_out"], true);
    let before = journal.meta().state;
    let meta = journal.process_exited(
        0,
        ProcessExit {
            code: Some(0),
            signal: None,
        },
    );
    fixture.runs.changed(before, &meta);
    let ended = ask(
        &fixture,
        &mine,
        "output.wait",
        json!({ "run_id": "o2", "from": 11 }),
    );
    assert_eq!(ended["result"]["ended"], true);
    assert_eq!(ended["result"]["text"], "");
    let hidden = ask(&fixture, &mine, "output.wait", json!({ "run_id": "o3" }));
    assert_eq!(hidden["error"]["code"], "not_found");
}

#[test]
fn a_run_handed_on_after_a_restart_reads_as_interrupted_and_ends_a_wait() {
    let fixture = fixture();
    let mine = start(&fixture, "h1", "acct", thread("s1", "t1"));
    start(&fixture, "h2", "acct", thread("s1", "t2"));
    fixture
        .runs
        .note("h2", RunNote::State(protocol::RunState::Resumed))
        .unwrap();
    let answer = ask(
        &fixture,
        &mine,
        "agent.wait",
        json!({ "run_id": "h2", "until": "done", "timeout_ms": 50 }),
    );
    assert_eq!(answer["result"]["state"], "interrupted");
    assert_eq!(answer["result"]["timed_out"], false);
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=Misty test",
            "-c",
            "user.email=test@misty.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

#[test]
fn an_agent_manages_worktrees_only_inside_the_folders_its_run_was_given() {
    let fixture = fixture();
    let base = std::fs::canonicalize(fixture._root.path()).unwrap();
    let (lent, read_only, elsewhere) = (base.join("lent"), base.join("read"), base.join("else"));
    for (folder, name) in [
        (&lent, "site"),
        (&read_only, "notes"),
        (&elsewhere, "other"),
    ] {
        let repo = folder.join(name);
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("readme.md"), "hello\n").unwrap();
        git(&repo, &["add", "readme.md"]);
        git(&repo, &["commit", "-q", "-m", "first"]);
    }
    let env = fixture.runs.api_env(
        "r1",
        "acct",
        Some(&thread("s1", "t1")),
        &[(lent.clone(), true), (read_only.clone(), false)],
        None,
    );
    let token = env
        .into_iter()
        .find(|(name, _)| name == TOKEN_ENV)
        .map(|(_, token)| token)
        .unwrap();
    let path = |path: &std::path::Path| path.to_string_lossy().into_owned();
    let site = lent.join("site");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&elsewhere, lent.join("door")).unwrap();

    let listed = ask(
        &fixture,
        &token,
        "worktree.list",
        json!({ "repo": path(&site) }),
    );
    assert_eq!(
        listed["result"]["worktrees"].as_array().unwrap().len(),
        1,
        "{listed}"
    );
    let info = ask(&fixture, &token, "git.info", json!({ "path": path(&site) }));
    assert_eq!(info["result"]["git"]["branch"], "main", "{info}");

    let added = ask(
        &fixture,
        &token,
        "worktree.add",
        json!({ "repo": path(&site), "path": path(&lent.join("site-fix")), "branch": "fix", "new_branch": true }),
    );
    assert_eq!(added["result"]["worktree"]["branch"], "fix", "{added}");
    assert!(lent.join("site-fix/readme.md").exists());

    for (method, params) in [
        (
            "worktree.add",
            json!({ "repo": path(&site), "path": path(&elsewhere.join("site-out")) }),
        ),
        (
            "worktree.list",
            json!({ "repo": path(&elsewhere.join("other")) }),
        ),
        (
            "git.info",
            json!({ "path": path(&elsewhere.join("other")) }),
        ),
        (
            "worktree.add",
            json!({ "repo": path(&read_only.join("notes")), "path": path(&lent.join("notes-copy")) }),
        ),
        (
            "worktree.add",
            json!({ "repo": path(&site), "path": format!("{}/../else/sneak", path(&lent)) }),
        ),
        (
            "worktree.add",
            json!({ "repo": path(&site), "path": path(&lent.join("door/through")) }),
        ),
    ] {
        let refused = ask(&fixture, &token, method, params.clone());
        assert!(refused["result"].is_null(), "{method} {params}: {refused}");
    }
    assert!(!elsewhere.join("site-out").exists());
    assert!(!elsewhere.join("through").exists());
    assert!(!lent.join("notes-copy").exists());
    let notes = ask(
        &fixture,
        &token,
        "worktree.list",
        json!({ "repo": path(&read_only.join("notes")) }),
    );
    assert!(notes["result"]["worktrees"].is_array(), "{notes}");

    let removed = ask(
        &fixture,
        &token,
        "worktree.remove",
        json!({ "path": path(&lent.join("site-fix")) }),
    );
    assert_eq!(removed["result"]["removed"], true, "{removed}");
    assert!(!lent.join("site-fix").exists());

    let none = fixture
        .runs
        .api_env("r2", "acct", Some(&thread("s1", "t2")), &[], None);
    let bare = none
        .into_iter()
        .find(|(name, _)| name == TOKEN_ENV)
        .map(|(_, token)| token)
        .unwrap();
    let refused = ask(
        &fixture,
        &bare,
        "worktree.list",
        json!({ "repo": path(&site) }),
    );
    assert_eq!(refused["error"]["code"], "not_allowed", "{refused}");
}

struct Written(Arc<Mutex<Vec<u8>>>);

impl Write for Written {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn attach_app(fixture: &Fixture) -> (Arc<crate::clients::Client>, Arc<Mutex<Vec<u8>>>) {
    let written = Arc::new(Mutex::new(Vec::new()));
    let client = Arc::new(crate::clients::Client {
        outbox: crate::outbox::Outbox::start(Written(written.clone()), 1 << 20).unwrap(),
        class: crate::peer::PeerClass::App,
    });
    fixture.clients.insert(1, client.clone());
    (client, written)
}

#[test]
fn a_prompt_reaches_misty_as_a_note_for_another_agent_of_the_same_space() {
    let fixture = fixture();
    let mine = start(&fixture, "p1", "acct", thread("s1", "t1"));
    let to = |space: Option<&str>, thread: &str| {
        let mut params =
            json!({ "channel": "scout", "thread": thread, "text": "Check the launch plan." });
        if let Some(space) = space {
            params["space"] = json!(space);
        }
        params
    };
    let closed = ask(&fixture, &mine, "agent.prompt", to(None, "t9"));
    assert_eq!(closed["error"]["code"], "not_available");
    assert!(closed["error"]["message"]
        .as_str()
        .unwrap()
        .contains("Misty is closed"));
    let elsewhere = ask(&fixture, &mine, "agent.prompt", to(Some("s2"), "t9"));
    assert_eq!(elsewhere["error"]["code"], "not_allowed");
    let own = ask(&fixture, &mine, "agent.prompt", to(None, "t1"));
    assert_eq!(own["error"]["code"], "not_allowed");
    let own_channel = ask(
        &fixture,
        &mine,
        "agent.prompt",
        json!({ "channel": "c1", "text": "hi" }),
    );
    assert_eq!(own_channel["error"]["code"], "not_allowed");
    let long = ask(
        &fixture,
        &mine,
        "agent.prompt",
        json!({ "channel": "scout", "thread": "t9", "text": "x".repeat(2001) }),
    );
    assert_eq!(long["error"]["code"], "too_long");
    let (client, written) = attach_app(&fixture);
    let sent = ask(&fixture, &mine, "agent.prompt", to(Some("s1"), "t9"));
    assert_eq!(sent["result"]["forwarded"], true, "{sent}");
    let again = ask(&fixture, &mine, "agent.prompt", to(None, "t9"));
    assert_eq!(again["error"]["code"], "too_soon");
    fixture.clients.remove(1);
    Arc::try_unwrap(client).ok().unwrap().outbox.close();
    let bytes = written.lock().unwrap().clone();
    let mut reader = bytes.as_slice();
    let frame: protocol::HostFrame =
        protocol::wire::read_message(&mut reader, protocol::wire::MAX_FRAME).unwrap();
    assert_eq!(
        frame,
        protocol::HostFrame::Event(protocol::HostEvent::AgentPrompt {
            run_id: "p1".into(),
            agent: Some("Agent p1".into()),
            thread: ThreadRef {
                space: "s1".into(),
                channel: "scout".into(),
                thread: "t9".into(),
            },
            text: "Check the launch plan.".into(),
        })
    );
}

#[test]
fn terminal_api_supports_schema_status_report_wait_state_label_and_events() {
    let fixture = fixture();
    let workspace = tempfile::tempdir().unwrap();
    let folder = workspace.path().canonicalize().unwrap();
    let env = fixture.runs.api_env(
        "t-run",
        "acct",
        Some(&thread("s1", "t1")),
        &[(folder.clone(), true)],
        Some("/usr/bin"),
    );
    let token = env
        .into_iter()
        .find(|(name, _)| name == TOKEN_ENV)
        .map(|(_, token)| token)
        .unwrap();

    // schema method documents OSC 7501 & methods
    let schema = ask(&fixture, &token, "schema", json!({}));
    assert_eq!(schema["result"]["protocol"], "json-lines");
    assert!(schema["result"]["methods"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["name"] == "status.report"));

    // Spawn a terminal in the granted folder
    let spawned = ask(
        &fixture,
        &token,
        "terminal.spawn",
        json!({ "id": "api-t1", "folder": folder.to_string_lossy() }),
    );
    assert_eq!(spawned["result"]["terminal"]["id"], "api-t1", "{spawned}");

    // Subscribe to events in a background reader
    let mut sub_stream = ipc::connect_local_stream(&fixture.socket).unwrap();
    writeln!(
        sub_stream,
        "{}",
        json!({
            "id": 99,
            "token": token,
            "method": "events.subscribe",
            "params": { "terminal_id": "api-t1", "include_output": false }
        })
    )
    .unwrap();
    let mut sub_reader = BufReader::new(sub_stream);
    let mut sub_ack = String::new();
    sub_reader.read_line(&mut sub_ack).unwrap();
    assert!(sub_ack.contains("\"subscribed\":true"), "{sub_ack}");

    // Set custom label & report status
    let labeled = ask(
        &fixture,
        &token,
        "terminal.label",
        json!({ "id": "api-t1", "label": "Build" }),
    );
    assert_eq!(labeled["result"]["custom_label"], "Build");

    let reported = ask(
        &fixture,
        &token,
        "status.report",
        json!({ "id": "api-t1", "state": "blocked", "agent": "claude" }),
    );
    assert_eq!(reported["result"]["state"], "blocked");
    assert_eq!(reported["result"]["agent"], "claude");

    // terminal.list returns agent, state, and custom_label
    let listed = ask(&fixture, &token, "terminal.list", json!({}));
    let entry = listed["result"]["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "api-t1")
        .unwrap();
    assert_eq!(entry["agent"], "claude");
    assert_eq!(entry["state"], "blocked");
    assert_eq!(entry["custom_label"], "Build");

    // terminal.wait matches state predicate immediately
    let waited = ask(
        &fixture,
        &token,
        "terminal.wait",
        json!({ "id": "api-t1", "state": "blocked", "timeout_ms": 1000 }),
    );
    assert_eq!(waited["result"]["matched"], true);
    assert_eq!(waited["result"]["timed_out"], false);
    assert_eq!(waited["result"]["state"], "blocked");

    // Resize & close
    let resized = ask(
        &fixture,
        &token,
        "terminal.resize",
        json!({ "id": "api-t1", "cols": 120, "rows": 40 }),
    );
    assert_eq!(resized["result"]["cols"], 120);

    // Subscriber received terminal.state event
    let mut evt_line = String::new();
    sub_reader.read_line(&mut evt_line).unwrap();
    let evt: Value = serde_json::from_str(&evt_line).unwrap();
    assert_eq!(evt["event"], "terminal.state");
    assert_eq!(evt["id"], "api-t1");

    let closed = ask(&fixture, &token, "terminal.close", json!({ "id": "api-t1" }));
    assert_eq!(closed["result"]["closed"], true);
}

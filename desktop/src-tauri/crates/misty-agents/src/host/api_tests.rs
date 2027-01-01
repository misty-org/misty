use std::io::{BufRead, BufReader, Write};
use std::sync::Mutex;

use misty_core::protocol::{ProcessExit, RunNote};

use super::*;
use crate::host::clients::Clients;
use crate::host::notify::{Notice, Notices};
use crate::host::runs::journal::Journal;
use crate::host::settings::Settings;

struct Fixture {
    runs: Arc<Runs>,
    socket: std::path::PathBuf,
    notices: Arc<Mutex<Vec<Notice>>>,
    _runtime: tokio::runtime::Runtime,
    _root: tempfile::TempDir,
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
        socket,
        notices: seen,
        _runtime: runtime,
        _root: root,
    }
}

fn start(fixture: &Fixture, run_id: &str, account: &str) -> String {
    let env = fixture
        .runs
        .api_env(run_id, account, &[], Some("/usr/bin"), "");
    let journal = fixture.runs.journal().open(run_id, account).unwrap();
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
    let env = fixture
        .runs
        .api_env("r1", "acct", &[], Some("/usr/bin"), "");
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
    let again = fixture.runs.api_env("r1", "acct", &[], None, "");
    assert_eq!(
        again.iter().find(|(name, _)| name == TOKEN_ENV),
        env.iter().find(|(name, _)| name == TOKEN_ENV)
    );
}

#[test]
fn a_finished_runs_token_stops_working() {
    let fixture = fixture();
    let token = start(&fixture, "f1", "acct");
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
    let token = start(&fixture, "n1", "acct");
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
    assert_eq!(notice.route, None);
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
        &[(lent.clone(), true), (read_only.clone(), false)],
        None,
        "",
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

    let none = fixture.runs.api_env("r2", "acct", &[], None, "");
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

#[test]
fn terminal_api_supports_schema_status_report_wait_state_label_and_events() {
    let fixture = fixture();
    let workspace = tempfile::tempdir().unwrap();
    let folder = workspace.path().canonicalize().unwrap();
    let env = fixture.runs.api_env(
        "t-run",
        "acct",
        &[(folder.clone(), true)],
        Some("/usr/bin"),
        "",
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

    let closed = ask(
        &fixture,
        &token,
        "terminal.close",
        json!({ "id": "api-t1" }),
    );
    assert_eq!(closed["result"]["closed"], true);
}

#[test]
fn an_unknown_token_or_method_is_refused() {
    let fixture = fixture();
    let token = start(&fixture, "r1", "acct");
    let refused = ask(&fixture, "not-a-token-at-all", "ping", json!({}));
    assert_eq!(refused["error"]["code"], "not_allowed");
    let unknown = ask(&fixture, &token, "agent.list", json!({}));
    assert_eq!(unknown["error"]["code"], "unknown_method");
}

#[test]
fn bot_run_tokens_are_refused_for_all_terminal_ops_and_forced_worktree_remove() {
    let fixture = fixture();
    let workspace = tempfile::tempdir().unwrap();
    let folder = workspace.path().canonicalize().unwrap();
    let repo = folder.join("site");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("readme.md"), "hello\n").unwrap();
    git(&repo, &["add", "readme.md"]);
    git(&repo, &["commit", "-q", "-m", "first"]);

    let env = fixture.runs.api_env_for_bot(
        "bot-run-1",
        "acct",
        &[(folder.clone(), true)],
        Some("/usr/bin"),
    );
    let bot_token = env
        .into_iter()
        .find(|(name, _)| name == TOKEN_ENV)
        .map(|(_, token)| token)
        .unwrap();

    for method in [
        "terminal.spawn",
        "terminal.split",
        "terminal.prompt",
        "terminal.read",
        "terminal.wait",
        "terminal.close",
        "terminal.resize",
        "terminal.label",
        "terminal.resume",
    ] {
        let refused = ask(
            &fixture,
            &bot_token,
            method,
            json!({ "id": "t1", "folder": folder.to_string_lossy() }),
        );
        assert_eq!(
            refused["error"]["code"], "not_allowed",
            "bot token must be refused for {method}: {refused}"
        );
    }

    let added = ask(
        &fixture,
        &bot_token,
        "worktree.add",
        json!({
            "repo": repo.to_string_lossy(),
            "path": folder.join("site-wt").to_string_lossy(),
            "branch": "fix",
            "new_branch": true,
        }),
    );
    assert_eq!(added["result"]["worktree"]["branch"], "fix", "{added}");

    let forced = ask(
        &fixture,
        &bot_token,
        "worktree.remove",
        json!({
            "path": folder.join("site-wt").to_string_lossy(),
            "force": true,
        }),
    );
    assert_eq!(
        forced["error"]["code"], "not_allowed",
        "bot token must be refused for worktree.remove force: true: {forced}"
    );
    assert!(folder.join("site-wt").exists());
}

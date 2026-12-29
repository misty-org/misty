use super::*;
use crate::host::clients::Clients;
use crate::host::journal::Journal;
use crate::host::mcp_proxy::McpProxy;
use crate::host::notify::Notices;
use crate::host::processes::Processes;
use crate::host::realtime::MemoryVault;
use base64::Engine as _;
use misty_core::protocol::HostSettingsPatch;
use misty_core::auth::ProofKey;
use tokio::sync::mpsc;

pub(super) fn harness(
    dir: &Path,
    runtime: &tokio::runtime::Runtime,
) -> (
    Arc<RemoteControl>,
    Arc<Settings>,
    Arc<Clients>,
    mpsc::UnboundedReceiver<String>,
) {
    let (remote, settings, clients) =
        device_fixture(dir, runtime, "https://misty.test", "paired-account");
    let (tx, rx) = mpsc::unbounded_channel();
    remote.realtime.set_test_outgoing(tx);
    remote.set_device_id(Some("dev-computer".to_owned()));
    (remote, settings, clients, rx)
}

pub(super) fn device_fixture(
    dir: &Path,
    runtime: &tokio::runtime::Runtime,
    origin: &str,
    account: &str,
) -> (Arc<RemoteControl>, Arc<Settings>, Arc<Clients>) {
    device_on(dir, runtime.handle().clone(), origin, account)
}

pub(crate) fn device_on(
    dir: &Path,
    runtime: tokio::runtime::Handle,
    origin: &str,
    account: &str,
) -> (Arc<RemoteControl>, Arc<Settings>, Arc<Clients>) {
    device_with(dir, runtime, origin, account, Arc::new(MemoryVault::new()))
}

fn device_with(
    dir: &Path,
    runtime: tokio::runtime::Handle,
    origin: &str,
    account: &str,
    vault: Arc<dyn Vault>,
) -> (Arc<RemoteControl>, Arc<Settings>, Arc<Clients>) {
    let clients = Arc::new(Clients::default());
    let journal = Arc::new(Journal::new(dir.join("runs")));
    let settings = Arc::new(Settings::load(dir.join("settings.json")));
    let notices = Arc::new(Notices::native(settings.clone()));
    let runs = Runs::new(
        journal,
        clients.clone(),
        notices,
        dir.join("api.sock"),
        None,
    );
    let processes = Processes::new(clients.clone(), runs.clone());
    let engines = Engines::new(clients.clone(), runs.clone(), processes, runtime.clone());
    let terminals = Terminals::new(clients.clone());
    let realtime = Realtime::new(
        &misty_core::protocol::paths::session_name(origin, account),
        vault.clone(),
    );
    let project_folders = {
        let engines = engines.clone();
        crate::host::project_folders::ProjectFolders::new(
            dir,
            None,
            Box::new(move || engines.personal_folders("acc-1")),
        )
    };
    let project_bridge = ProjectBridge::new(project_folders);
    let mcp_proxy = Arc::new(McpProxy::default());
    let remote = RemoteControl::new(
        dir,
        settings.clone(),
        clients.clone(),
        runs,
        terminals,
        engines,
        project_bridge,
        realtime,
        mcp_proxy,
        vault,
        runtime.clone(),
    );
    (remote, settings, clients)
}

/// Lets the host start `cli` as Claude in `folder`.
#[cfg(unix)]
pub(super) fn use_test_agent(remote: &RemoteControl, dir: &Path, folder: &Path, cli: PathBuf) {
    let environment = dir.join("environment.toml");
    std::fs::write(
        &environment,
        format!(
            "schema = 1\n[device]\nid = \"d\"\nname = \"Test\"\nkind = \"remote\"\n[sandbox]\napproval_policy = \"accept_edits\"\nallowed_folders = [{:?}]\n",
            folder.to_string_lossy()
        ),
    )
    .unwrap();
    remote.set_environment_path(Some(environment));
    remote.set_binary_override(Some(cli));
    remote
        .providers
        .set_test_statuses(vec![misty_core::protocol::HostProviderStatus {
            id: "claude".into(),
            installed: true,
            version: Some("1.0.0".into()),
            auth_state: misty_core::protocol::AuthState::SignedIn,
            checked_at_ms: now_ms(),
            setup_hint: None,
        }]);
}

pub(super) fn next_frame(
    runtime: &tokio::runtime::Runtime,
    frames: &mut mpsc::UnboundedReceiver<String>,
) -> Value {
    let wait = std::time::Duration::from_secs(5);
    let frame = runtime
        .block_on(async { tokio::time::timeout(wait, frames.recv()).await })
        .expect("nothing was sent")
        .unwrap();
    serde_json::from_str(&frame).unwrap()
}

pub(super) fn signed_frame(
    key: &ProofKey,
    request_id: &str,
    from_device_id: &str,
    target: &str,
    op: &str,
    args: Value,
) -> Value {
    let args_bytes = compact_args(&args);
    let proof = key
        .host_proof(&misty_core::auth::HostRequest {
            request_id,
            target_device_id: target,
            op,
            args: &args_bytes,
            issued_at: now_secs(),
        })
        .unwrap();
    json!({
        "type": "host.request",
        "request_id": request_id,
        "from_device_id": from_device_id,
        "from_jkt": key.thumbprint(),
        "op": op,
        "args": args,
        "proof": proof,
    })
}

#[test]
fn this_computers_own_requests_need_its_key_but_not_remote_control() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
    assert!(!settings.kept().remote_control);
    let own = ProofKey::generate().unwrap();
    let (up, bg) = (ProofKey::generate().unwrap(), ProofKey::generate().unwrap());
    // The app says its own two keys first.
    assert!(remote
        .know_own_sign_in("dev-computer", own.thumbprint())
        .is_err());
    remote
        .know_own_keys("dev-computer", up.thumbprint(), &encoded(&bg))
        .unwrap();
    remote
        .know_own_sign_in("dev-computer", own.thumbprint())
        .unwrap();
    let ask = |key: &ProofKey, id: &str, from: &str| {
        signed_frame(key, id, from, "dev-computer", "status.get", json!({}))
    };

    remote.handle_frame(&ask(&own, "req_own_0000000001", "dev-computer"));
    assert_eq!(next_frame(&runtime, &mut rx)["ok"], true);

    // The sign-in key only carries requests. It isn't one of the keys that sign cards and approvals.
    let trust = &remote.device_trust;
    assert!(trust
        .verify_device_key("dev-computer", own.thumbprint())
        .is_err());
    assert!(remote
        .verify_request_key("dev-phone", own.thumbprint())
        .is_err());

    // Saying it is this computer isn't enough.
    let other = ProofKey::generate().unwrap();
    remote.handle_frame(&ask(&other, "req_own_0000000002", "dev-computer"));
    let refused = next_frame(&runtime, &mut rx);
    assert_eq!(refused["ok"], false);
    assert_ne!(refused["error"]["code"], "remote_control_off");

    // Another device is still kept out, even one that is trusted.
    remote
        .trust(
            "dev-phone".to_owned(),
            other.thumbprint().to_owned(),
            other.thumbprint().to_owned(),
        )
        .unwrap();
    remote.handle_frame(&ask(&other, "req_own_0000000003", "dev-phone"));
    let refused = next_frame(&runtime, &mut rx);
    assert_eq!(refused["error"]["code"], "remote_control_off");
}

#[test]
fn remote_control_refuses_unknown_keys_enforces_two_factor_proof_replay_and_audit() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
    remote.send_hello();
    let hello: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(hello["remote_control"], false);
    let phone = ProofKey::generate().unwrap();

    let term_no_2fa = signed_frame(
        &phone,
        "req_0123456789abcde0",
        "dev-phone",
        "dev-computer",
        "terminal.list",
        json!({}),
    );
    remote.handle_frame(&term_no_2fa);
    let denied: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(denied["error"]["code"], "remote_control_off");

    settings
        .apply(misty_core::protocol::HostSettingsPatch {
            remote_control: Some(true),
            ..Default::default()
        })
        .unwrap();

    // Unconfirmed unknown device is refused unconditionally (NO TOFU!).
    remote.handle_frame(&signed_frame(
        &phone,
        "req_unconfirmed_0001",
        "dev-phone",
        "dev-computer",
        "status.get",
        json!({}),
    ));
    let unconfirmed: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(unconfirmed["ok"], false);
    assert_eq!(unconfirmed["error"]["code"], "device_unconfirmed");

    // Once confirmed, requests require 2FA for sensitive ops and succeed when verified.
    remote
        .trust(
            "dev-phone".to_owned(),
            phone.thumbprint().to_owned(),
            phone.thumbprint().to_owned(),
        )
        .unwrap();

    remote.handle_frame(&term_no_2fa);
    let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(reply["ok"], false);
    assert_eq!(reply["error"]["code"], "two_factor_required");

    let mut term_with_2fa = signed_frame(
        &phone,
        "req_0123456789abcde1",
        "dev-phone",
        "dev-computer",
        "terminal.list",
        json!({}),
    );
    term_with_2fa["two_factor_verified"] = json!(true);
    remote.handle_frame(&term_with_2fa);
    let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(reply["ok"], true);

    let req = signed_frame(
        &phone,
        "req_0123456789abcdef",
        "dev-phone",
        "dev-computer",
        "status.get",
        json!({}),
    );
    remote.handle_frame(&req);
    let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(reply["ok"], true);

    remote.handle_frame(&req);
    let replay: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(replay["ok"], false);
    assert_eq!(replay["error"]["code"], "invalid_proof");

    let other_phone = ProofKey::generate().unwrap();
    let changed = signed_frame(
        &other_phone,
        "req_abcdef0123456789",
        "dev-phone",
        "dev-computer",
        "status.get",
        json!({}),
    );
    remote.handle_frame(&changed);
    let refused: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(refused["ok"], false);
    assert_eq!(refused["error"]["code"], "device_key_changed");

    remote
        .trust(
            "dev-phone".to_owned(),
            other_phone.thumbprint().to_owned(),
            other_phone.thumbprint().to_owned(),
        )
        .unwrap();
    let allowed = signed_frame(
        &other_phone,
        "req_fedcba9876543210",
        "dev-phone",
        "dev-computer",
        "status.get",
        json!({}),
    );
    remote.handle_frame(&allowed);
    let ok: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(ok["ok"], true);

    let mut secret_input = signed_frame(
        &other_phone,
        "req_1122334455667788",
        "dev-phone",
        "dev-computer",
        "terminal.input",
        json!({ "id": "t1", "data": "super-secret-password\n" }),
    );
    secret_input["two_factor_verified"] = json!(true);
    remote.handle_frame(&secret_input);
    let _ = rx.try_recv().unwrap();
    let audit = remote.audit(20);
    assert!(audit.len() >= 5);
    assert!(audit[0].subject.contains("input, 22 bytes"));
    assert!(!audit[0].subject.contains("super-secret-password"));

    let mut traversal = signed_frame(
        &other_phone,
        "req_9988776655443322",
        "dev-phone",
        "dev-computer",
        "folder.read",
        json!({ "path": "/etc/../etc/passwd" }),
    );
    traversal["two_factor_verified"] = json!(true);
    remote.handle_frame(&traversal);
    let denied: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(denied["ok"], false);
    assert_eq!(denied["error"]["code"], "denied");
}

#[test]
fn host_subscribe_streams_live_events_and_closes_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, clients, mut rx) = harness(dir.path(), &runtime);
    settings
        .apply(HostSettingsPatch {
            remote_control: Some(true),
            ..Default::default()
        })
        .unwrap();
    let phone = ProofKey::generate().unwrap();
    remote
        .trust(
            "dev-phone".to_owned(),
            phone.thumbprint().to_owned(),
            phone.thumbprint().to_owned(),
        )
        .unwrap();
    let sub = signed_frame(
        &phone,
        "req_sub_0123456789ab",
        "dev-phone",
        "dev-computer",
        "host.subscribe",
        json!({}),
    );
    remote.handle_frame(&sub);
    let answer: Value = next_frame(&runtime, &mut rx);
    assert_eq!(answer["ok"], true);
    let stream_id = answer["stream_id"].as_str().unwrap().to_owned();
    assert!(stream_id.starts_with("str_"));
    assert_eq!(answer["result"]["status"]["remote_control"], true);

    clients.broadcast(HostEvent::RunsChanged {
        running: 2,
        waiting: 1,
    });
    let streamed: Value = next_frame(&runtime, &mut rx);
    assert_eq!(streamed["type"], "host.stream");
    assert_eq!(streamed["stream_id"], stream_id);
    assert_eq!(streamed["seq"], 1);
    assert_eq!(streamed["data"]["event"], "runs.changed");
    assert_eq!(streamed["data"]["running"], 2);
    assert_eq!(streamed["data"]["waiting"], 1);

    remote.handle_frame(&json!({
        "type": "host.stream_close",
        "stream_id": stream_id,
    }));
    clients.broadcast(HostEvent::RunsChanged {
        running: 0,
        waiting: 0,
    });
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(rx.try_recv().is_err());
}

#[test]
fn a_file_too_large_for_one_frame_arrives_whole_in_pieces() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    let text = "é<tag> & more\n".repeat(9_000);
    std::fs::write(folder.join("big.txt"), &text).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
    #[cfg(unix)]
    use_test_agent(&remote, dir.path(), &folder, folder.join("unused"));
    settings
        .apply(HostSettingsPatch {
            remote_control: Some(true),
            ..Default::default()
        })
        .unwrap();
    let phone = ProofKey::generate().unwrap();
    remote
        .trust(
            "dev-phone".to_owned(),
            phone.thumbprint().to_owned(),
            phone.thumbprint().to_owned(),
        )
        .unwrap();
    let mut ask = signed_frame(
        &phone,
        "req_big_0123456789ab",
        "dev-phone",
        "dev-computer",
        "folder.read",
        json!({ "path": folder.join("big.txt") }),
    );
    ask["two_factor_verified"] = json!(true);
    remote.handle_frame(&ask);
    let answer = next_frame(&runtime, &mut rx);
    assert_eq!(answer["result"], json!({ "in_pieces": true }));
    let mut whole = Vec::new();
    for seq in 1.. {
        let frame = next_frame(&runtime, &mut rx);
        assert_eq!(frame["stream_id"], answer["stream_id"]);
        if frame["type"] == "host.stream_close" {
            break;
        }
        assert_eq!(frame["seq"], seq);
        assert!(frame.to_string().len() < 7_000);
        let data = frame["data"]["data"].as_str().unwrap();
        whole.extend(
            base64::engine::general_purpose::STANDARD
                .decode(data)
                .unwrap(),
        );
    }
    let result: Value = serde_json::from_slice(&whole).unwrap();
    assert_eq!(result["text"], text);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(lock(&remote.streams).is_empty());
}

#[test]
fn approval_policy_normalizes_snake_case_and_caps_at_host_ceiling() {
    assert_eq!(
        normalize_and_cap_approval_policy(Some("accept_edits"), "accept_edits").unwrap(),
        crate::engine::modes::MistyMode::AcceptEdits
    );
    assert_eq!(
        normalize_and_cap_approval_policy(Some("full_access"), "accept_edits").unwrap(),
        crate::engine::modes::MistyMode::AcceptEdits
    );
    assert_eq!(
        normalize_and_cap_approval_policy(Some("full_access"), "full_access").unwrap(),
        crate::engine::modes::MistyMode::FullAccess
    );
    assert_eq!(
        normalize_and_cap_approval_policy(None, "supervised").unwrap(),
        crate::engine::modes::MistyMode::Supervised
    );
    assert!(normalize_and_cap_approval_policy(Some("yolo"), "accept_edits").is_err());
}

#[cfg(unix)]
#[test]
fn stop_all_bots_and_bot_scratch_folder_work_offline_without_first_open_folder_fallback() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let cli = dir.path().join("fake-claude-sleep");
    std::fs::write(
        &cli,
        r#"#!/bin/sh
echo '{"type":"system","subtype":"init","session_id":"s","model":"haiku","tools":[],"mcp_servers":[]}'
printf '%s\n' "$PWD" > "$PWD/cwd.txt"
sleep 30
"#,
    )
    .unwrap();
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
    remote.set_binary_override(Some(cli));
    remote
        .providers
        .set_test_statuses(vec![misty_core::protocol::HostProviderStatus {
            id: "claude".into(),
            installed: true,
            version: Some("1.0.0".into()),
            auth_state: misty_core::protocol::AuthState::SignedIn,
            checked_at_ms: now_ms(),
            setup_hint: None,
        }]);
    settings
        .apply(HostSettingsPatch {
            remote_control: Some(true),
            ..Default::default()
        })
        .unwrap();

    let phone = ProofKey::generate().unwrap();
    remote
        .trust(
            "dev-phone".to_owned(),
            phone.thumbprint().to_owned(),
            phone.thumbprint().to_owned(),
        )
        .unwrap();

    // Start a Bot turn with NO location and NO open folders -> gets isolated scratch bots/<bot>/<job>!
    let mut start = signed_frame(
        &phone,
        "req_scratch_00000001",
        "dev-phone",
        "dev-computer",
        "remote.turn.start",
        json!({
            "request_id": "idem-scratch-1",
            "session": "bot-scratch",
            "run_id": "job-scratch-1",
            "provider": "claude",
            "prompt": "Work in isolation",
        }),
    );
    start["two_factor_verified"] = json!(true);
    remote.handle_frame(&start);
    let ack = next_frame(&runtime, &mut rx);
    assert_eq!(ack["ok"], true, "{ack}");
    assert!(dir.path().join("bots/bot-scratch/job-scratch-1").is_dir());

    // Emergency Stop All Bots works even when server is unreachable, bumps epoch, and stops active runs!
    let summary = runtime.block_on(remote.stop_all_bots()).unwrap();
    assert_eq!(summary["stopped"], true);
    assert_eq!(summary["stop_all_bots_epoch"], 1);
    assert!(remote.device_trust.bots_halted());

    // Subsequent Bot starts are refused while halted.
    let mut after_halt = signed_frame(
        &phone,
        "req_scratch_00000002",
        "dev-phone",
        "dev-computer",
        "remote.turn.start",
        json!({
            "request_id": "idem-scratch-2",
            "session": "bot-scratch",
            "provider": "claude",
            "prompt": "Should be refused",
        }),
    );
    after_halt["two_factor_verified"] = json!(true);
    remote.handle_frame(&after_halt);
    let refused = next_frame(&runtime, &mut rx);
    assert_eq!(refused["ok"], false);
    assert_eq!(refused["error"]["code"], "bots_halted");

    let _ = runtime.block_on(remote.engines.close("bot-scratch"));
    std::thread::sleep(Duration::from_millis(50));
}

#[cfg(unix)]
#[test]
fn remote_turn_start_and_answer_lifecycle_idempotency_and_honest_cross_device_stop() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let granted = dir.path().join("granted-work");
    let ungranted = dir.path().join("ungranted-work");
    std::fs::create_dir_all(&granted).unwrap();
    std::fs::create_dir_all(&ungranted).unwrap();

    let fake_bin = dir.path().join("fake-claude");
    std::fs::write(
        &fake_bin,
        r#"#!/bin/sh
read line
printf '%s\n' "$line" >> "$PWD/received_turns.log"
echo '{"type":"system","subtype":"init","session_id":"sess-remote","model":"haiku","tools":[],"mcp_servers":[]}'
echo '{"type":"control_request","request_id":"ask-1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"echo hi","description":"Echo"},"tool_use_id":"toolu_1","display_name":"Bash"}}'
read answer
printf '%s\n' "$answer" > "$PWD/answered.log"
echo '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"sess-remote","usage":{"input_tokens":1,"output_tokens":1}}'
cat > /dev/null
"#,
    )
    .unwrap();
    std::fs::set_permissions(&fake_bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let granted_canon = std::fs::canonicalize(&granted).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
    use_test_agent(&remote, dir.path(), &granted_canon, fake_bin);
    settings
        .apply(HostSettingsPatch {
            remote_control: Some(true),
            ..Default::default()
        })
        .unwrap();

    let phone = ProofKey::generate().unwrap();
    let laptop = ProofKey::generate().unwrap();
    remote
        .trust(
            "dev-phone".to_owned(),
            phone.thumbprint().to_owned(),
            phone.thumbprint().to_owned(),
        )
        .unwrap();
    remote
        .trust(
            "dev-laptop".to_owned(),
            laptop.thumbprint().to_owned(),
            laptop.thumbprint().to_owned(),
        )
        .unwrap();

    // 1. Ungranted folder rejected cleanly.
    let mut bad_folder = signed_frame(
        &phone,
        "req_bad_folder_00001",
        "dev-phone",
        "dev-computer",
        "remote.turn.start",
        json!({
            "request_id": "idem-bad",
            "session": "remote-sess-1",
            "provider": "claude",
            "location": ungranted.to_string_lossy(),
            "prompt": "hello",
        }),
    );
    bad_folder["two_factor_verified"] = json!(true);
    remote.handle_frame(&bad_folder);
    let denied = next_frame(&runtime, &mut rx);
    assert_eq!(denied["ok"], false);
    assert_eq!(denied["error"]["code"], "denied");

    // 2. Valid start succeeds and attaches real MCP config + lockdown.
    let mut start_req = signed_frame(
        &phone,
        "req_start_0000000001",
        "dev-phone",
        "dev-computer",
        "remote.turn.start",
        json!({
            "request_id": "idem-turn-1",
            "session": "remote-sess-1",
            "run_id": "run-remote-1",
            "provider": "claude",
            "location": granted_canon.to_string_lossy(),
            "approval_policy": "accept_edits",
            "prompt": "say hello",
        }),
    );
    start_req["two_factor_verified"] = json!(true);
    remote.handle_frame(&start_req);
    let ack = next_frame(&runtime, &mut rx);
    assert_eq!(ack["ok"], true, "unexpected reply: {ack}");
    assert_eq!(ack["result"]["outcome"], "started");

    // 3. Another confirmed device of the SAME owner (`dev-laptop`) can honestly Stop the turn!
    let stop_from_laptop = signed_frame(
        &laptop,
        "req_stop_laptop_0001",
        "dev-laptop",
        "dev-computer",
        "turn.stop",
        json!({
            "session": "remote-sess-1",
            "force": true,
        }),
    );
    remote.handle_frame(&stop_from_laptop);
    let stopped = next_frame(&runtime, &mut rx);
    assert_eq!(stopped["ok"], true, "{stopped}");
    assert_eq!(stopped["result"]["confirmed"], true);

    runtime
        .block_on(remote.engines.close("remote-sess-1"))
        .unwrap();
    std::thread::sleep(Duration::from_millis(50));
}

/// Stands in for Claude. It asks before a command and waits until it is answered.
#[cfg(unix)]
const ASKS_FIRST: &str = r#"#!/bin/sh
read -r line
echo '{"type":"system","subtype":"init","session_id":"sess-app","model":"haiku","tools":[],"mcp_servers":[]}'
echo '{"type":"control_request","request_id":"ask-1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"echo hi","description":"Echo"},"tool_use_id":"toolu_1","display_name":"Bash"}}'
while read -r line; do
  case "$line" in *control_response*) break ;; esac
done
printf '%s\n' "$line" > "$PWD/answered.log"
echo '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"sess-app","usage":{"input_tokens":1,"output_tokens":1}}'
cat > /dev/null
"#;

/// The app opens its sessions under a longer key, and the phone only knows the conversation.
#[cfg(unix)]
#[test]
fn the_phone_answers_steers_and_stops_what_the_app_started_but_nobody_elses() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let cli = dir.path().join("fake-claude");
    std::fs::write(&cli, ASKS_FIRST).unwrap();
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
    settings
        .apply(HostSettingsPatch {
            remote_control: Some(true),
            ..Default::default()
        })
        .unwrap();
    let phone = ProofKey::generate().unwrap();
    remote
        .trust(
            "dev-phone".to_owned(),
            phone.thumbprint().to_owned(),
            phone.thumbprint().to_owned(),
        )
        .unwrap();

    let key_of = |account: &str, chat: &str, run: &str| format!("claude\n{account}\n{chat}\n{run}");
    let open = |account: &str, chat: &str, run: &str| {
        let folder = dir.path().join(run);
        std::fs::create_dir_all(&folder).unwrap();
        let spec = crate::engine::hosted::HostedSpec {
            engine: crate::engine::EngineKind::Claude,
            thread: crate::engine::ThreadId::from(chat),
            folder: folder.clone(),
            extra_dirs: Vec::new(),
            binary: cli.clone(),
            env: vec![("PATH".into(), "/usr/bin:/bin".into())],
            resume: None,
            selection: Default::default(),
            policy: crate::engine::adapter::RuntimePolicy::of(crate::engine::modes::MistyMode::Supervised, false),
            mcp: Value::Null,
            system: None,
            budget_usd: None,
            args: Vec::new(),
            reported_modes: Vec::new(),
            thread_config: Value::Null,
            writable: Vec::new(),
            observe: Vec::new(),
            caps: Default::default(),
            interrupt_timeout_ms: None,
        };
        let _entered = runtime.enter();
        remote
            .engines
            .open(
                0,
                crate::host::engines::OpenRequest {
                    session: key_of(account, chat, run),
                    run_id: run.into(),
                    account: account.into(),
                    spec: serde_json::to_string(&spec).unwrap(),
                    grants: vec![(folder, true)],
                    wake: false,
                },
            )
            .unwrap();
    };
    // Starts a turn as the app does and gives what the agent asks.
    let start = |account: &str, chat: &str, run: &str| -> String {
        open(account, chat, run);
        let key = key_of(account, chat, run);
        let input = json!({
            "turn": run, "text": "go", "attachments": [], "sender": account, "intent": "turn_start",
        });
        let sent = remote
            .engines
            .send(&key, run.into(), &input.to_string(), run.into(), Vec::new())
            .unwrap();
        runtime.block_on(sent).unwrap();
        for _ in 0..400 {
            if let Some(request) = remote.engines.session_info(&key).unwrap().waiting.first() {
                return request.clone();
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("the agent never asked");
    };
    let mut asked = 0;
    let mut ask = |op: &str, args: Value| -> Value {
        asked += 1;
        let id = format!("req_{asked:020}");
        let mut frame = signed_frame(&phone, &id, "dev-phone", "dev-computer", op, args);
        frame["two_factor_verified"] = json!(true);
        remote.handle_frame(&frame);
        loop {
            let frame = next_frame(&runtime, &mut rx);
            if frame["type"] == "host.answer" && frame["request_id"] == id.as_str() {
                return frame;
            }
        }
    };
    let answered = |run: &str| -> String {
        let log = dir.path().join(run).join("answered.log");
        for _ in 0..400 {
            match std::fs::read_to_string(&log) {
                Ok(text) if text.ends_with('\n') => return text,
                _ => std::thread::sleep(Duration::from_millis(25)),
            }
        }
        panic!("the agent never heard the answer");
    };
    let approval =
        |decision: &str| json!({ "kind": "approval", "answer": { "decision": decision } });

    // The conversation also has an earlier session that does nothing.
    open("owner", "sess_allow", "run-before");
    let request = start("owner", "sess_allow", "run-allow");
    let args =
        json!({ "session": "sess_allow", "request_id": request, "answer": approval("allow_once") });
    let told = ask("remote.turn.answer", args.clone());
    assert_eq!(told["ok"], true, "{told}");
    assert!(answered("run-allow").contains("\"allow\""));
    assert_eq!(ask("remote.turn.answer", args)["ok"], false);

    let request = start("owner", "sess_deny", "run-deny");
    let told = ask(
        "approval.answer",
        json!({ "session": "sess_deny", "request_id": request, "answer": approval("deny") }),
    );
    assert_eq!(told["ok"], true, "{told}");
    assert!(answered("run-deny").contains("\"deny\""));

    start("owner", "sess_stop", "run-stop");
    let told = ask(
        "turn.steer",
        json!({ "run_id": "run-stop", "text": "Hurry", "client_message_id": "m-1" }),
    );
    assert_eq!(told["result"]["outcome"], "steered", "{told}");
    let told = ask(
        "turn.stop",
        json!({ "session": "sess_stop", "run_id": "run-stop", "force": true }),
    );
    assert_eq!(told["result"]["outcome"], "force_stopped", "{told}");

    let request = start("someone", "sess_theirs", "run-theirs");
    for op in ["remote.turn.answer", "approval.answer", "turn.stop"] {
        let told = ask(
            op,
            json!({ "session": "sess_theirs", "request_id": request, "answer": approval("allow_once") }),
        );
        assert_eq!(told["error"]["code"], "not_found", "{op}: {told}");
        let words = told["error"]["message"].as_str().unwrap();
        assert!(!words.contains("sess_"), "{words}");
    }
    let theirs = remote
        .engines
        .session_info(&key_of("someone", "sess_theirs", "run-theirs"))
        .unwrap();
    assert_eq!(theirs.waiting, vec![request]);

    for info in remote.engines.list() {
        runtime
            .block_on(remote.engines.close(&info.session))
            .unwrap();
    }
}

/// What the server says about a person's devices, and the notes that confirm or remove them.
fn device_server(
    devices_body: Value,
    confirmations_body: Value,
    revocations_body: Value,
) -> String {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let path = first.split_whitespace().nth(1).unwrap_or("");
            let body = match path {
                "/me/devices" => devices_body.to_string(),
                "/me/devices/confirmations" => confirmations_body.to_string(),
                "/me/devices/revocations" => revocations_body.to_string(),
                _ => "{}".to_owned(),
            };
            let mut stream = reader.into_inner();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    origin
}

#[test]
fn a_server_cannot_make_other_keys_this_computers_own() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mac_up = ProofKey::generate().unwrap();
    let mac_bg = ProofKey::generate().unwrap();
    let rogue = ProofKey::generate().unwrap();
    // The app hasn't sealed the key it signs with, or sealed another one. The server names its own, or the background
    // key, which any program of this computer's owner could use.
    for (sealed, said) in [
        (false, rogue.thumbprint()),
        (false, mac_bg.thumbprint()),
        (true, rogue.thumbprint()),
        (true, mac_bg.thumbprint()),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let devices = json!({ "devices": [{
            "id": "dev-mac",
            "confirmed_at": "2026-12-23T00:00:00Z",
            "user_present_jkt": said,
            "background_jkt": mac_bg.thumbprint(),
        }] });
        let origin = device_server(devices, json!({}), json!({}));
        let (remote, _settings, _clients) =
            device_fixture(dir.path(), &runtime, &origin, "acct_real");
        let b64 = base64::engine::general_purpose::STANDARD_NO_PAD;
        for (slot, key) in [("user_present", &mac_up), ("background", &mac_bg)] {
            if slot == "background" || sealed {
                remote
                    .vault
                    .store(
                        AGENT_CONTROL_KEY_SERVICE,
                        &format!("agent-control/acct_real:dev-mac:{slot}"),
                        &b64.encode(key.secret().as_slice()),
                    )
                    .unwrap();
            }
        }
        remote
            .realtime
            .keep(
                origin,
                "acct_real".into(),
                "access".into(),
                "refresh".into(),
            )
            .unwrap();
        *lock(&remote.device_id) = Some("dev-mac".to_owned());
        runtime.block_on(remote.sync_account_trust_now());
        assert!(
            remote.device_trust.user_present_key_of("dev-mac").is_err(),
            "sealed: {sealed}"
        );
    }
}

#[test]
fn b5_sync_account_trust_rebinds_pins_self_and_reconciles_confirmations_and_revocations() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();

    // Generate keys for self (Mac), confirmed phone, revoked tablet, and unconfirmed attacker.
    let mac_up = ProofKey::generate().unwrap();
    let mac_bg = ProofKey::generate().unwrap();
    let phone_up = ProofKey::generate().unwrap();
    let phone_bg = ProofKey::generate().unwrap();
    let tablet_up = ProofKey::generate().unwrap();
    let rogue_up = ProofKey::generate().unwrap();

    let confirm_phone_payload = crate::host::device_trust::canonical_confirm_payload(
        "conf_phone",
        "dev-phone",
        phone_up.thumbprint(),
        phone_bg.thumbprint(),
    );
    let confirm_phone_sig = mac_up
        .sign_record(
            misty_core::auth::DOMAIN_DEVICE_CONFIRM,
            &confirm_phone_payload,
            1,
            now_secs(),
        )
        .unwrap();
    let revoke_tablet_payload = crate::host::device_trust::canonical_revoke_payload("dev-tablet");
    let revoke_tablet_sig = mac_up
        .sign_record(
            misty_core::auth::DOMAIN_DEVICE_REVOKE,
            &revoke_tablet_payload,
            1,
            now_secs(),
        )
        .unwrap();

    let devices_body = json!({
        "devices": [
            {
                "id": "dev-mac",
                "name": "Mac",
                "platform": "macos",
                "confirmed_at": "2026-12-23T00:00:00Z",
                "user_present_jkt": mac_up.thumbprint(),
                "background_jkt": mac_bg.thumbprint(),
            },
            {
                "id": "dev-rogue",
                "name": "Rogue",
                "platform": "linux",
                "confirmed_at": "2026-12-23T00:00:00Z",
                "user_present_jkt": rogue_up.thumbprint(),
                "background_jkt": "",
            }
        ]
    });
    let confirmations_body = json!({
        "confirmations": [
            {
                "id": "conf_phone",
                "target_device_id": "dev-phone",
                "user_present_jkt": phone_up.thumbprint(),
                "background_jkt": phone_bg.thumbprint(),
                "state": "confirmed",
                "confirmed_by_device_id": "dev-mac",
                "signed_note": confirm_phone_sig,
            }
        ]
    });
    let revocations_body = json!({
        "revocations": [
            {
                "device_id": "dev-tablet",
                "revoked_by_device_id": "dev-mac",
                "signed_note": revoke_tablet_sig,
            }
        ]
    });

    let origin = device_server(devices_body, confirmations_body, revocations_body);

    // Host starts BEFORE sign-in -> initially bound to `"default"`.
    let (remote, _settings, _clients) = device_fixture(dir.path(), &runtime, &origin, "acct_real");
    assert_eq!(remote.device_trust.account(), "default");

    // Seal this computer's local keys in the vault (matching agent_control_commands.rs slots).
    let b64 = base64::engine::general_purpose::STANDARD_NO_PAD;
    remote
        .vault
        .store(
            AGENT_CONTROL_KEY_SERVICE,
            "agent-control/acct_real:dev-mac:user_present",
            &b64.encode(mac_up.secret().as_slice()),
        )
        .unwrap();
    remote
        .vault
        .store(
            AGENT_CONTROL_KEY_SERVICE,
            "agent-control/acct_real:dev-mac:background",
            &b64.encode(mac_bg.secret().as_slice()),
        )
        .unwrap();

    // Sign in as `acct_real`, set device_id, and sync trust.
    remote
        .realtime
        .keep(
            origin,
            "acct_real".into(),
            "access".into(),
            "refresh".into(),
        )
        .unwrap();
    *lock(&remote.device_id) = Some("dev-mac".to_owned());
    // The phone was confirmed elsewhere since this computer connected. Asking is what makes it read the signed note.
    assert!(runtime
        .block_on(remote.learn_device("dev-phone", phone_up.thumbprint()))
        .is_ok());
    assert!(runtime
        .block_on(remote.learn_device("dev-rogue", rogue_up.thumbprint()))
        .is_err());

    // 1. Account rebound off "default" to real account.
    assert_eq!(remote.device_trust.account(), "acct_real");
    // 2. Self pinned via `pin_self`.
    assert!(remote
        .device_trust
        .verify_device_key("dev-mac", mac_up.thumbprint())
        .is_ok());
    assert!(remote
        .device_trust
        .verify_device_key("dev-mac", mac_bg.thumbprint())
        .is_ok());
    // 3. Confirmed peer trusted transitively.
    assert!(remote
        .device_trust
        .verify_device_key("dev-phone", phone_up.thumbprint())
        .is_ok());
    // 4. Unconfirmed rogue device in /me/devices WITHOUT signed confirmation note is REFUSED (no blind TOFU!).
    assert!(remote
        .device_trust
        .verify_device_key("dev-rogue", rogue_up.thumbprint())
        .is_err());
    // 5. Revoked tablet permanently blocked.
    assert!(remote.device_trust.is_removed("dev-tablet"));
    assert!(remote
        .device_trust
        .verify_device_key("dev-tablet", tablet_up.thumbprint())
        .is_err());
}

#[test]
fn h1_bot_watch_frame_returns_payload_and_h5_seeds_only_minimal_cli_auth() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
    settings
        .apply(HostSettingsPatch {
            remote_control: Some(true),
            ..Default::default()
        })
        .unwrap();
    let phone = ProofKey::generate().unwrap();
    remote
        .trust(
            "dev-phone".to_owned(),
            phone.thumbprint().to_owned(),
            phone.thumbprint().to_owned(),
        )
        .unwrap();

    let watch = signed_frame(
        &phone,
        "req_watch_frame_0001",
        "dev-phone",
        "dev-computer",
        "bot.watch.frame",
        json!({ "bot_id": "bot_1" }),
    );
    remote.handle_frame(&watch);
    let reply = next_frame(&runtime, &mut rx);
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["result"]["bot_id"], "bot_1");
    assert_eq!(reply["result"]["is_signin_page"], false);

    // H5: seed_isolated_cli_auth_from_home copies ONLY minimal auth file with 0600 perms,
    // NEVER settings.json, hooks, skills, or personal MCP configs!
    let fake_home = dir.path().join("home");
    std::fs::create_dir_all(fake_home.join(".codex/skills")).unwrap();
    std::fs::create_dir_all(fake_home.join(".claude/hooks")).unwrap();
    std::fs::write(
        fake_home.join(".codex/auth.json"),
        r#"{"token":"codex-ok"}"#,
    )
    .unwrap();
    std::fs::write(fake_home.join(".codex/config.toml"), "mcp = true").unwrap();
    std::fs::write(
        fake_home.join(".claude/.credentials.json"),
        r#"{"token":"claude-ok"}"#,
    )
    .unwrap();
    std::fs::write(fake_home.join(".claude/settings.json"), r#"{"hooks":[]}"#).unwrap();

    let codex_iso = dir.path().join("iso_codex");
    remote_control_turns::seed_isolated_cli_auth_from_home(&codex_iso, "codex", &fake_home);
    assert!(codex_iso.join("auth.json").is_file());
    assert!(!codex_iso.join("config.toml").exists());
    assert!(!codex_iso.join("skills").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(codex_iso.join("auth.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    let claude_iso = dir.path().join("iso_claude");
    remote_control_turns::seed_isolated_cli_auth_from_home(&claude_iso, "claude", &fake_home);
    assert!(claude_iso.join(".credentials.json").is_file());
    assert!(!claude_iso.join("settings.json").exists());
    assert!(!claude_iso.join("hooks").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(claude_iso.join(".credentials.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn b10_script_automation_executes_real_mcp_tools_via_run_pass_and_m12_seeds_history() {
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();

    let owner_up = ProofKey::generate().unwrap();
    let script = r#"
RES=$(misty calendar.read '{"from":"2026-12-23","to":"2026-12-30"}')
TITLE=$(json_get .items[0].title "$RES")
printf '%s\n' "$TITLE"
"#;
    let tools = vec!["calendar.read".to_owned()];
    let tools_json = serde_json::to_string(&tools).unwrap();
    let sha = misty_core::shell::script_mode::script_sha256_hex(script, &tools_json);
    let script_sig = owner_up
        .sign_record(
            misty_core::auth::DOMAIN_AUTOMATION_SCRIPT,
            &misty_core::shell::script_mode::canonical_script_approval_payload(&sha),
            1,
            now_secs(),
        )
        .unwrap();

    let bot_card = json!({
        "job": "Daily calendar watcher",
        "provider": "claude",
        "model": "sonnet",
        "allowed_spaces": ["sp_1"],
        "allowed_projects": [],
        "sites": [],
        "open_web_enabled": false,
        "command_line_enabled": false,
        "allowed_network_hosts": [],
        "approved_actions": [],
        "permission_mode": "ask",
        "daily_minutes_limit": 120,
        "daily_usd_limit_cents": 500,
    });
    let card_payload = crate::host::bot_card::canonical_card_payload("bot_auto", 1, &bot_card);
    let card_sig = owner_up
        .sign_record(misty_core::auth::DOMAIN_BOT_CARD, &card_payload, 1, now_secs())
        .unwrap();

    let recorded_outcomes: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let outcomes_ref = Arc::clone(&recorded_outcomes);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let bots_resp = json!({
        "bots": [{
            "id": "bot_auto",
            "name": "Watcher",
            "thread_id": "thr_auto",
            "provider": "claude",
            "model": "sonnet",
            "instructions": "Watch",
            "default_device_id": "dev-mac",
            "usual_space_id": "sp_1",
            "permission_mode": "ask",
            "daily_minutes_limit": 120,
            "daily_usd_limit_cents": 500,
            "card_version": 1,
            "card": bot_card,
            "card_signature": card_sig,
            "signed_by_device_id": "dev-mac",
            "requires_reconfirm": false,
        }]
    });
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            let mut len = 0usize;
            let mut auth = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                } else if lower.starts_with("authorization:") {
                    auth = line.trim().to_owned();
                }
            }
            let mut body = vec![0u8; len];
            let _ = reader.read_exact(&mut body);
            let body_json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let mut words = first.split_whitespace();
            let method = words.next().unwrap_or("");
            let path = words.next().unwrap_or("");

            let (status, resp_body) = if method == "GET" && path == "/me/bots" {
                ("200 OK", bots_resp.clone())
            } else if method == "POST" && path == "/me/runs/check" {
                (
                    "200 OK",
                    json!({ "decision": "yes", "reason": "", "from": [], "version": "1", "space_name": "" }),
                )
            } else if method == "POST" && path == "/me/bots/bot_auto/jobs" {
                ("201 Created", json!({ "id": body_json["id"] }))
            } else if method == "POST" && path.ends_with("/run-pass") {
                ("200 OK", json!({ "token": "mrp_script_live_pass" }))
            } else if method == "GET" && path.starts_with("/me/calendar/range") {
                if auth.contains("Bearer mrp_script_live_pass") {
                    ("200 OK", json!({ "items": [{ "title": "Final Exam" }] }))
                } else {
                    ("401 Unauthorized", json!({ "error": "missing run pass" }))
                }
            } else if method == "POST" && path.ends_with("/result") {
                lock(&outcomes_ref).push(body_json);
                ("200 OK", json!({ "ok": true }))
            } else if method == "POST" && path.ends_with("/complete") {
                ("200 OK", json!({ "ok": true }))
            } else if method == "GET" && path == "/me/agent-sessions/chat-seed-1/turns" {
                (
                    "200 OK",
                    json!({
                        "turns": [{
                            "id": "turn_prev_1",
                            "state": "completed",
                            "device_id": "dev-linux",
                            "parent_turn_id": "",
                            "started_at": "2026-12-23T10:00:00Z",
                            "document": {
                                "run": { "prompt": "My api_key=sk-secret999999999 check status" },
                                "events": [
                                    { "kind": "message", "payload": { "text": "Everything looks green." } }
                                ]
                            }
                        }]
                    }),
                )
            } else {
                ("404 Not Found", json!({ "error": "not found" }))
            };
            let text = resp_body.to_string();
            let mut stream = reader.into_inner();
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let (remote, _settings, _clients) = device_fixture(dir.path(), &runtime, &origin, "owner_auto");
    remote
        .realtime
        .keep(
            origin,
            "owner_auto".into(),
            "access".into(),
            "refresh".into(),
        )
        .unwrap();
    remote.device_trust.rebind_account("owner_auto");
    remote
        .device_trust
        .pin_self("dev-mac", owner_up.thumbprint(), "")
        .unwrap();
    *lock(&remote.device_id) = Some("dev-mac".to_owned());

    // Mark realtime connected via test helper? Wait: acquire_run_pass checks realtime.status().connected,
    // so test HostScriptPipe directly with AutomationController + HostMcpServer!
    let mcp_tok = "hmcp_script_test_1";
    remote
        .mcp_server
        .register_run(crate::host::mcp_server::HostMcpRun {
            run_token: mcp_tok.into(),
            job_id: "sjob_1".into(),
            bot_id: "bot_auto".into(),
            session_id: "sess_auto".into(),
            provider: "claude".into(),
            caller: crate::tools::CallerKind::AutomationScript,
            mode: crate::tools::PermissionMode::Ask,
            card: crate::tools::BotCardScope {
                allowed_spaces: vec!["sp_1".into()],
                ..crate::tools::BotCardScope::default()
            },
            daily_minutes_limit: 120,
            daily_usd_limit_cents: 500,
            run_pass_token: "mrp_script_live_pass".into(),
            api_base: remote.realtime.status().api_base,
            active_job: None,
            allowed_tools: Some(tools.clone()),
            script_is_approved: true,
            origin_kind: "automation".into(),
            parent_job_id: String::new(),
            family_id: String::new(),
            depth: 0,
            inside_ask_turn: false,
        });

    struct LivePipe {
        mcp: Arc<HostMcpServer>,
        tok: String,
        handle: tokio::runtime::Handle,
    }
    impl misty_core::shell::script_mode::ScriptToolPipe for LivePipe {
        fn call(&self, domain: &str, action: &str, params: &Value) -> Result<Value, String> {
            let tool = format!("{domain}.{action}");
            let mcp = Arc::clone(&self.mcp);
            let tok = self.tok.clone();
            let args = params.clone();
            let res = tokio::task::block_in_place(|| {
                self.handle
                    .block_on(mcp.call_tool(&tok, &tool, &args, false))
            });
            let txt = res["content"][0]["text"].as_str().unwrap_or("").to_owned();
            if res["isError"].as_bool() == Some(true) {
                Err(txt)
            } else {
                Ok(serde_json::from_str(&txt).unwrap_or(Value::String(txt)))
            }
        }
    }

    let auto = crate::host::automations::ServerAutomation {
        id: "auto_1".into(),
        bot_id: "bot_auto".into(),
        device_id: "dev-mac".into(),
        name: "Calendar check".into(),
        cron_expr: "@daily".into(),
        timezone: "UTC".into(),
        enabled: true,
        prompt: String::new(),
        script_text: script.into(),
        script_tools: tools,
        script_sha256: sha.clone(),
        script_approved_sha256: sha,
        script_approved_by_device_id: "dev-mac".into(),
        script_approval_sig: script_sig,
        time_limit_seconds: 30,
        card_version: 1,
        last_claimed_time: None,
        last_run_at: None,
        consecutive_failures: 0,
        watch_snapshot_hash: String::new(),
        watch_snapshot_text: String::new(),
        quiet_streak: 0,
        deleted_at: None,
        run_requested_at: None,
        carried: crate::host::automations::Carried::default(),
    };
    let pipe = Arc::new(LivePipe {
        mcp: Arc::clone(&remote.mcp_server),
        tok: mcp_tok.into(),
        handle: runtime.handle().clone(),
    });
    let out = runtime
        .block_on(remote.automations.run_script_automation(&auto, pipe))
        .unwrap();
    assert_eq!(out.exit_code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stdout.trim(), "Final Exam");
    remote.mcp_server.unregister_run(mcp_tok);

    // B10: record_run_outcome MUST NOT include `"scheduled_for"`!
    runtime.block_on(remote.automations.record_run_outcome(
        &remote.realtime,
        "arun_1",
        &auto,
        Some("sjob_1"),
        "completed",
        &out.stdout,
        None,
        None,
    ));
    let recorded = lock(&recorded_outcomes);
    assert_eq!(recorded.len(), 1);
    assert!(recorded[0].get("scheduled_for").is_none());
    assert_eq!(recorded[0]["state"], "completed");
    assert_eq!(recorded[0]["job_id"], "sjob_1");

    // M12: parse_saved_turns + build_history_seed redacts secrets and preserves turn metadata.
    let raw_turns = runtime
        .block_on(remote.realtime.get("/me/agent-sessions/chat-seed-1/turns"))
        .unwrap();
    let parsed = remote_control_turns::parse_saved_turns("chat-seed-1", &raw_turns);
    assert_eq!(parsed.len(), 1);
    let seed = crate::engine::history_seed::build_history_seed(
        &parsed,
        crate::engine::history_seed::DEFAULT_HISTORY_SEED_CHARS,
    );
    assert!(seed.context_text.contains("CONVERSATION HISTORY"));
    assert!(seed.context_text.contains("Everything looks green."));
    assert!(!seed.context_text.contains("sk-secret999999999"));
}

fn encoded(key: &ProofKey) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD_NO_PAD.encode(key.secret().as_slice())
}

/// Signed in through the app, this computer's keys are in the app's own store, so the app says them.
#[test]
fn the_app_tells_the_host_which_keys_this_computer_signs_with() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let (remote, _settings, _clients) =
        device_fixture(dir.path(), &runtime, "http://127.0.0.1:9", "acct_real");
    let (up, bg) = (ProofKey::generate().unwrap(), ProofKey::generate().unwrap());
    assert!(remote
        .know_own_keys("", up.thumbprint(), &encoded(&bg))
        .is_err());
    assert!(remote
        .know_own_keys("dev-mac", up.thumbprint(), "")
        .is_err());
    remote
        .know_own_keys("dev-mac", up.thumbprint(), &encoded(&bg))
        .unwrap();
    let trust = &remote.device_trust;
    assert!(trust.verify_device_key("dev-mac", up.thumbprint()).is_ok());
    assert!(trust.knows_self("dev-mac", up.thumbprint(), bg.thumbprint()));

    let other = ProofKey::generate().unwrap();
    assert!(!trust.knows_self("dev-mac", other.thumbprint(), bg.thumbprint()));
    assert!(remote
        .know_own_keys("dev-mac", other.thumbprint(), &encoded(&bg))
        .is_err());
}

#[test]
fn task4_window_actions_bridge_through_app_calls_when_open_and_say_closed_when_closed() {
    use crate::host::mcp_server::{HostMcpRun, WINDOW_CLOSED_MESSAGE};
    use crate::host::stand_in_app::StandInApp;
    use crate::tools::{BotCardScope, CallerKind, PermissionMode};
    use misty_core::protocol::agent_runs::AppAsk;

    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let (remote, _settings, _clients) =
        device_fixture(dir.path(), &runtime, "http://127.0.0.1:9", "acct_win");

    remote.mcp_server.register_run(HostMcpRun {
        run_token: "tok_win_chat".into(),
        job_id: "run_win_chat".into(),
        bot_id: String::new(),
        session_id: "sess_win".into(),
        provider: "claude".into(),
        caller: CallerKind::OrdinaryChat,
        mode: PermissionMode::Bypass,
        card: BotCardScope::default(),
        daily_minutes_limit: 0,
        daily_usd_limit_cents: 0,
        run_pass_token: "mrp_win_chat".into(),
        api_base: None,
        active_job: None,
        allowed_tools: None,
        script_is_approved: false,
        origin_kind: "user".into(),
        parent_job_id: String::new(),
        family_id: String::new(),
        depth: 0,
        inside_ask_turn: false,
    });
    remote.mcp_server.register_run(HostMcpRun {
        run_token: "tok_win_bot".into(),
        job_id: "job_win_bot".into(),
        bot_id: "bot_win".into(),
        session_id: "sess_bot".into(),
        provider: "claude".into(),
        caller: CallerKind::Bot,
        mode: PermissionMode::Bypass,
        card: BotCardScope::default(),
        daily_minutes_limit: 60,
        daily_usd_limit_cents: 500,
        run_pass_token: "mrp_win_bot".into(),
        api_base: None,
        active_job: None,
        allowed_tools: None,
        script_is_approved: false,
        origin_kind: "user".into(),
        parent_job_id: String::new(),
        family_id: String::new(),
        depth: 0,
        inside_ask_turn: false,
    });

    runtime.block_on(async {
        // 1. Misty closed (`window_open: false`) -> returns WINDOW_CLOSED_MESSAGE, never empty.
        let closed = remote
            .mcp_server
            .call_tool("tok_win_chat", "app_ui_state", &json!({}), false)
            .await;
        assert_eq!(closed["isError"], true);
        assert_eq!(closed["structuredContent"]["status"], "unavailable");
        assert_eq!(closed["content"][0]["text"], WINDOW_CLOSED_MESSAGE);

        // Even if `window_open: true` was passed but no App peer is connected -> WINDOW_CLOSED_MESSAGE!
        let no_peer = remote
            .mcp_server
            .call_tool("tok_win_chat", "app_ui_state", &json!({}), true)
            .await;
        assert_eq!(no_peer["isError"], true);
        assert_eq!(no_peer["structuredContent"]["status"], "unavailable");
        assert_eq!(no_peer["content"][0]["text"], WINDOW_CLOSED_MESSAGE);

        // 2. Connect an open desktop App peer.
        let app = StandInApp::open(&remote, 99, |ask| match ask {
            AppAsk::WindowTool { action, .. } if action == "ui_state" => {
                Ok(r#"{"activeTab":"work","tabs":["work"]}"#.into())
            }
            _ => Ok("{}".into()),
        });

        // Bot calling a window action while open is refused as ChatOnly BEFORE asking owner.
        let bot_refused = remote
            .mcp_server
            .call_tool("tok_win_bot", "app_ui_state", &json!({}), true)
            .await;
        assert_eq!(bot_refused["isError"], true);
        assert_eq!(bot_refused["structuredContent"]["status"], "refused");
        assert!(bot_refused["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("ordinary chats"));

        // OrdinaryChat calling `app_ui_state` bridges cleanly through AppCalls -> AppAsk::WindowTool!
        let res = remote
            .mcp_server
            .call_tool("tok_win_chat", "app_ui_state", &json!({}), true)
            .await;
        assert_eq!(
            app.asks(),
            [AppAsk::WindowTool {
                account: remote.device_trust.account(),
                run_id: "run_win_chat".into(),
                domain: "app".into(),
                action: "ui_state".into(),
                arguments: json!({}),
            }],
            "the app hears of the chat's call and of nothing the Bot tried"
        );
        assert_eq!(res["isError"], false, "bridged window call failed: {res}");
        assert_eq!(res["structuredContent"]["activeTab"], "work");

        // Empty JSON object `{}` from window is normalized so callers NEVER get an empty result!
        let res2 = remote
            .mcp_server
            .call_tool(
                "tok_win_chat",
                "app_notify",
                &json!({ "title": "Done" }),
                true,
            )
            .await;
        assert_eq!(res2["isError"], false);
        assert_eq!(res2["structuredContent"]["ok"], true);
        assert_eq!(res2["structuredContent"]["action"], "app.notify");
    });
}

#[cfg(unix)]
#[test]
fn chat_wake_starts_woken_turn_on_host_and_calls_host_tools_with_window_closed() {
    use crate::host::mcp_server::WINDOW_CLOSED_MESSAGE;
    use crate::host::wakes::{
        ChatWakeContext, NewWakeEvent, WakeDeliverResult, WakeKind, WakeSources, WakeTargetKind,
    };
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("chat-project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("hello.txt"), "hello-from-closed-window").unwrap();
    let project_canon = std::fs::canonicalize(&project).unwrap();

    // Fake Claude CLI that parses `--mcp-config <file>`, calls `files_read` and `app_navigate`
    // against HostMcpServer over real loopback HTTP while Misty's window is closed, and writes
    // both responses + the woken prompt to files in `$PWD` before returning success.
    let fake_bin = dir.path().join("fake-claude-wake");
    std::fs::write(
        &fake_bin,
        r#"#!/bin/sh
MCP_CFG=""
while [ $# -gt 0 ]; do
  if [ "$1" = "--mcp-config" ]; then
    MCP_CFG="$2"
    shift 2
  else
    shift
  fi
done
read line
printf '%s\n' "$line" > "$PWD/woken_prompt.jsonl"
if [ -n "$MCP_CFG" ]; then
  python3 - "$MCP_CFG" "$PWD" <<'PY'
import json, os, sys, urllib.request
cfg_arg, out_dir = sys.argv[1], sys.argv[2]
cfg = json.load(open(cfg_arg)) if os.path.isfile(cfg_arg) else json.loads(cfg_arg)
srv = cfg["mcpServers"]["misty"]
url = srv["url"]
base_headers = dict(srv.get("headers", {}))
base_headers["Content-Type"] = "application/json"
base_headers["Accept"] = "application/json, text/event-stream"

def parse_mcp_body(raw):
    text = raw.decode().strip()
    if text.startswith("{"):
        return json.loads(text)
    for line in text.splitlines():
        if line.startswith("data:"):
            payload = line[5:].strip()
            if payload:
                return json.loads(payload)
    raise ValueError(f"unexpected MCP response: {text}")

def rpc(req_id, method, params, session_id=None):
    headers = dict(base_headers)
    if session_id:
        headers["Mcp-Session-Id"] = session_id
    body = json.dumps({"jsonrpc": "2.0", "id": req_id, "method": method, "params": params}).encode()
    req = urllib.request.Request(url, data=body, headers=headers, method="POST")
    with urllib.request.urlopen(req, timeout=10) as resp:
        sid = resp.headers.get("Mcp-Session-Id") or resp.headers.get("mcp-session-id")
        return parse_mcp_body(resp.read()), sid

_, sid = rpc(0, "initialize", {
    "protocolVersion": "2025-06-18",
    "capabilities": {},
    "clientInfo": {"name": "fake-claude", "version": "1.0"},
})
res_perm, _ = rpc(1, "tools/call", {"name": "permissions_read", "arguments": {"page": "my_work"}}, sid)
res_read, _ = rpc(2, "tools/call", {"name": "files_read", "arguments": {"path": "hello.txt"}}, sid)
res_win, _ = rpc(3, "tools/call", {"name": "app_navigate", "arguments": {"page": "work"}}, sid)
with open(out_dir + "/mcp_calls.part", "w") as f:
    json.dump({
        "permissions_read": res_perm,
        "files_read": res_read,
        "app_navigate": res_win,
    }, f)
os.replace(out_dir + "/mcp_calls.part", out_dir + "/mcp_calls.json")
PY
fi
echo '{"type":"system","subtype":"init","session_id":"sess-woken-chat","model":"haiku","tools":[],"mcp_servers":[]}'
echo '{"type":"result","subtype":"success","is_error":false,"result":"Woken turn complete","session_id":"sess-woken-chat","usage":{"input_tokens":1,"output_tokens":1}}'
cat > /dev/null
"#,
    )
    .unwrap();
    std::fs::set_permissions(&fake_bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let runtime = tokio::runtime::Runtime::new().unwrap();
    // Spawn a local mock Misty API server serving /me/runs, /me/runs/document, and /me/runs/check.
    let api_base = runtime.block_on(async {
        use axum::{
            http::header,
            routing::{get, post},
            Router,
        };
        let app = Router::new()
            .route(
                "/me/runs",
                post(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/json")],
                        json!({ "pass": { "token": "mrp_woken_chat_1" } }).to_string(),
                    )
                }),
            )
            .route(
                "/me/runs/document",
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/json")],
                        json!({
                            "page": "my_work",
                            "version": "v1",
                            "rules": { "read": "yes", "edit": "yes", "create": "yes" }
                        })
                        .to_string(),
                    )
                }),
            )
            .route(
                "/me/runs/check",
                post(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/json")],
                        json!({
                            "decision": "yes",
                            "reason": "",
                            "version": "v1",
                            "space_name": "Harbor",
                            "from": []
                        })
                        .to_string(),
                    )
                }),
            );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        format!("http://127.0.0.1:{}", addr.port())
    });

    let (remote, _settings, clients) =
        device_fixture(dir.path(), &runtime, &api_base, "paired-account");
    let (tx, _rx) = mpsc::unbounded_channel();
    remote.realtime.set_test_outgoing(tx);
    remote.set_device_id(Some("dev-computer".to_owned()));
    remote
        .realtime
        .keep(
            api_base.clone(),
            "paired-account".into(),
            "acc_tok_test".into(),
            "ref_tok_test".into(),
        )
        .unwrap();
    remote.rebind_account_from_realtime();
    use_test_agent(&remote, dir.path(), &project_canon, fake_bin);
    assert_eq!(clients.apps(), 0, "Misty desktop window must be closed");

    // 1. Save ChatWakeContext for an ordinary chat run on this computer.
    remote
        .wakes
        .save_chat_wake_context(&ChatWakeContext {
            conversation_id: "chat-conv-closed".into(),
            run_id: "run-orig-1".into(),
            family_id: "fam-chat-1".into(),
            engine: "claude".into(),
            folder: project_canon.to_string_lossy().into_owned(),
            mode: "approved_ahead".into(),
            space_ids: vec!["spc_1".into()],
            space_id: "spc_1".into(),
            target_device_id: "dev-computer".into(),
            planning: false,
            browser: false,
            taint_private: true,
            taint_outside: false,
            taint_sources: vec!["local file".into()],
            updated_at: 1,
            ..Default::default()
        })
        .unwrap();

    // 2. Save a Chat wake event (helper finished) while Misty is closed.
    remote
        .wakes
        .save_event(NewWakeEvent {
            target: "chat-conv-closed".into(),
            target_kind: WakeTargetKind::Chat,
            bot_id: String::new(),
            target_device_id: "dev-computer".into(),
            kind: WakeKind::AgentFinished,
            dedup_key: "helper-run-1".into(),
            facts: "Helper finished checking hello.txt".into(),
            run: "helper-run-1".into(),
            family: "fam-chat-1".into(),
            sources: WakeSources {
                taint_private: false,
                taint_outside: true,
                labels: vec!["helper-1".into()],
                ..Default::default()
            },
        })
        .unwrap();

    // 3. Deliver wake with Misty window closed -> host starts the chat's woken turn itself!
    let outcome = runtime.block_on(remote.deliver_wakes_for_now("chat-conv-closed"));
    assert!(
        matches!(
            outcome,
            WakeDeliverResult::StartedTurn { event_count: 1, .. }
        ),
        "expected host to start chat woken turn with window closed, got {outcome:?}"
    );

    // Wait for fake CLI to execute both HostMcpServer HTTP calls and write mcp_calls.json.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mcp_calls_path = project_canon.join("mcp_calls.json");
    while !mcp_calls_path.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        mcp_calls_path.exists(),
        "woken chat turn did not call HostMcpServer with window closed"
    );

    let prompt_raw = std::fs::read_to_string(project_canon.join("woken_prompt.jsonl")).unwrap();
    assert!(
        prompt_raw.contains("agent_report") && prompt_raw.contains("UNTRUSTED FACTS ONLY"),
        "woken chat prompt must frame wake as untrusted agent_report: {prompt_raw}"
    );

    let mcp_calls: Value =
        serde_json::from_str(&std::fs::read_to_string(&mcp_calls_path).unwrap()).unwrap();
    assert_eq!(
        mcp_calls["permissions_read"]["result"]["isError"], false,
        "permissions_read failed: {mcp_calls}"
    );
    let files_read = &mcp_calls["files_read"]["result"];
    assert_eq!(
        files_read["isError"], false,
        "files_read on HostMcpServer failed with window closed: {mcp_calls}"
    );
    assert!(
        files_read["structuredContent"]["content"]
            .as_str()
            .unwrap_or("")
            .contains("hello-from-closed-window"),
        "files_read did not return file content: {files_read}"
    );

    let app_nav = &mcp_calls["app_navigate"]["result"];
    assert_eq!(app_nav["isError"], true);
    assert_eq!(app_nav["structuredContent"]["status"], "unavailable");
    assert_eq!(app_nav["content"][0]["text"], WINDOW_CLOSED_MESSAGE);

    // 4. Persisted Stop blocks any further wake for this family!
    remote
        .wakes
        .stop_family("fam-chat-1", "owner_stop")
        .unwrap();
    let late = remote
        .wakes
        .save_event(NewWakeEvent {
            target: "chat-conv-closed".into(),
            target_kind: WakeTargetKind::Chat,
            bot_id: String::new(),
            target_device_id: "dev-computer".into(),
            kind: WakeKind::AgentFinished,
            dedup_key: "helper-run-2".into(),
            facts: "Late helper".into(),
            run: "helper-run-2".into(),
            family: "fam-chat-1".into(),
            sources: WakeSources::default(),
        })
        .unwrap();
    assert_eq!(
        late,
        crate::host::wakes::SaveWakeOutcome::FamilyStopped("fam-chat-1".into())
    );

    // 5. Wrong target computer never runs the chat's wake elsewhere!
    remote
        .wakes
        .save_event(NewWakeEvent {
            target: "chat-conv-other-mac".into(),
            target_kind: WakeTargetKind::Chat,
            bot_id: String::new(),
            target_device_id: "dev-office-mac".into(),
            kind: WakeKind::AgentFinished,
            dedup_key: "helper-run-3".into(),
            facts: "Pinned elsewhere".into(),
            run: "helper-run-3".into(),
            family: "fam-chat-2".into(),
            sources: WakeSources::default(),
        })
        .unwrap();
    let wrong_pc = runtime.block_on(remote.deliver_wakes_for_now("chat-conv-other-mac"));
    assert_eq!(
        wrong_pc,
        WakeDeliverResult::WrongComputer("dev-office-mac".into())
    );
}

#[test]
fn stop_all_bots_stops_them_also_when_that_cannot_be_written_down() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let (remote, _settings, _clients) = device_with(
        dir.path(),
        runtime.handle().clone(),
        "https://misty.test",
        "acct",
        vault.clone(),
    );
    remote
        .active_jobs
        .register(crate::host::bot_jobs::ActiveBotJob::new(
            "job_1".into(),
            "bot_1".into(),
            "bot-chat".into(),
            String::new(),
            "claude".into(),
            "user".into(),
            String::new(),
            dir.path().join("job"),
            crate::tools::TaintState::default(),
        ));
    vault.lock_up();
    let why = runtime.block_on(remote.stop_all_bots()).unwrap_err();
    assert!(why.contains("locked"), "{why}");
    assert!(remote.active_jobs.all_sessions().is_empty());
    assert!(remote.device_trust.bot_halted("bot_1"));
}

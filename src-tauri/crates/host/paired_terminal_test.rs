mod server {
    include!("paired_terminal_server_test.rs");
}

fn wire_paired_realtime(remote: &Arc<RemoteControl>) {
    let control = Arc::downgrade(remote);
    remote.realtime.on_connected(Arc::new(move |id| {
        let Some(host) = control.upgrade() else {
            return;
        };
        host.close_all_streams();
        host.set_device_id(id);
        host.send_hello();
    }));
    let control = Arc::downgrade(remote);
    remote.realtime.on_host_control(Arc::new(move |frame| {
        if let Some(host) = control.upgrade() {
            host.handle_frame(frame);
        }
    }));
}

fn paired_fixture() -> Option<PathBuf> {
    let Some(home) = std::env::var_os("MISTY_TEST_PAIRED_HOME") else {
        let tmp = tempfile::tempdir_in("/tmp").unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let host = root.join("test-host");
        std::fs::create_dir(root.join(".misty")).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), &host).unwrap();
        let status = Command::new(host)
            .env_clear()
            .env("MISTY_TEST_PAIRED_HOME", &root)
            .env("MISTY_DATA_ROOT", &root)
            .env("HOME", &root)
            .env("TMPDIR", &root)
            .env("PATH", "/usr/bin:/bin")
            .env("SHELL", "/bin/sh")
            .env("NO_PROXY", "*")
            .current_dir(&root)
            .args([
                "--ignored",
                "--exact",
                std::thread::current().name().unwrap(),
                "--nocapture",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        return None;
    };
    assert_eq!(std::env::var_os("HOME").unwrap(), home);
    let home = PathBuf::from(home);
    assert_eq!(std::env::current_dir().unwrap(), home);
    assert_eq!(std::env::current_exe().unwrap(), home.join("test-host"));
    assert_eq!(std::env::var_os("MISTY_DATA_ROOT").unwrap(), home);
    Some(home)
}

// A real PTY and two independent device proofs. No network, native keychain,
// live account, or user's home. Only run explicitly on a PTY-capable host.
#[test]
#[ignore = "needs a local PTY and the platform terminal sandbox"]
fn paired_shell_signs_and_reconnects_in_an_isolated_host() {
    use std::time::{Duration, Instant};
    let Some(home) = paired_fixture() else {
        return;
    };
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, settings, _, mut rx) = harness(&root, &runtime);
    remote
        .realtime
        .keep(
            "https://misty.test".into(),
            "paired-account".into(),
            "test".into(),
            "test".into(),
        )
        .unwrap();
    settings
        .apply(HostSettingsPatch {
            remote_control: Some(true),
            ..Default::default()
        })
        .unwrap();
    for name in ["personal", "other", "space"] {
        let project = root.join(name);
        std::fs::create_dir(&project).unwrap();
        let thread = (name == "space").then(|| protocol::ThreadRef {
            space: "space".into(),
            channel: "chat".into(),
            thread: "thread".into(),
        });
        remote.engines.add_test_project(
            if name == "other" {
                "different-account"
            } else {
                "paired-account"
            },
            project,
            thread,
        );
    }
    let machine = ProofKey::generate().unwrap();
    let other = ProofKey::generate().unwrap();
    let snapshots = std::cell::RefCell::new(Vec::new());
    let mut send = |key: &ProofKey, name: &str, op: &str, args: Value| {
        let request_id = random_id("req_");
        let mut frame = signed_frame(key, &request_id, name, "dev-computer", op, args);
        frame["two_factor_verified"] = json!(true);
        remote.handle_frame(&frame);
        loop {
            let reply: Value =
                serde_json::from_str(&rx.try_recv().expect("no host answer")).unwrap();
            if reply["request_id"] == request_id {
                return reply;
            }
            if reply["data"]["event"] == "snapshot" {
                snapshots.borrow_mut().push(reply);
            }
        }
    };
    let folder = root.join("personal");
    let list = json!({"scope":"personal"});
    let inventory = send(&machine, "first", "terminal.list", list.clone());
    assert_eq!(inventory["result"]["folders"], json!([folder]));
    assert!(inventory["result"].get("herdr").is_none());
    assert_eq!(
        send(
            &machine,
            "first",
            "terminal.open",
            json!({"scope":"personal","folder":root.join("space")})
        )["error"]["code"],
        "denied"
    );
    let open = send(
        &machine,
        "first",
        "terminal.open",
        json!({"scope":"personal","folder":folder}),
    );
    let id = open["result"]["id"].as_str().expect("no shell id");
    assert_eq!(open["result"]["created"], true);
    assert!(remote.terminals.list().is_empty());
    let attached = send(&machine, "first", "terminal.attach", json!({"id":id}));
    let stream = attached["stream_id"].as_str().unwrap();
    assert_eq!(
        send(
            &machine,
            "first",
            "terminal.resize",
            json!({"id":id,"cols":120,"rows":32})
        )["ok"],
        true
    );
    assert_eq!(
        send(
            &machine,
            "first",
            "terminal.input",
            json!({"id":id,"data":"printf 'PAIRED_%s\\n' READY\r"})
        )["ok"],
        true
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !remote
        .terminals
        .read_text(id, 50)
        .unwrap()
        .contains("PAIRED_READY")
    {
        assert!(Instant::now() < deadline, "no paired shell output");
        std::thread::sleep(Duration::from_millis(50));
    }
    remote.close_stream(stream);
    let other_list = send(&other, "second", "terminal.list", list.clone());
    assert_eq!(other_list["result"]["terminals"], json!([]));
    for op in [
        "terminal.attach",
        "terminal.input",
        "terminal.resize",
        "terminal.close",
    ] {
        assert_eq!(
            send(&other, "second", op, json!({"id":id}))["error"]["code"],
            "denied"
        );
    }
    let inventory = send(&machine, "first", "terminal.list", list);
    assert_eq!(inventory["result"]["terminals"][0]["id"], id);
    let again = send(&machine, "first", "terminal.attach", json!({"id":id}));
    assert_eq!(again["result"]["folder"], json!(folder));
    remote.close_stream(again["stream_id"].as_str().unwrap());
    assert_eq!(
        send(&machine, "first", "terminal.close", json!({"id":id}))["ok"],
        true
    );
    assert_eq!(remote.terminals.count(), 0);
}

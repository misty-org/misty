// Run explicitly after building packages/terminal-tui. A separate test process gives the
// real host a temporary home, private sockets and a real installed sibling without touching
// a developer's login session, Misty host, PTYs or default Herdr session.
#[test]
#[ignore = "needs the debug misty-tui binary and permission to allocate a PTY"]
fn bundled_tui_opens_in_an_isolated_host_pty() {
    use super::{Clients, OpenRequest, Terminals};
    use protocol::HostEvent;
    use std::process::{Command, Stdio};
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};
    let executable = std::env::current_exe().unwrap();
    if std::env::var_os("MISTY_ISOLATED_TUI_TEST").is_none() {
        let test_dir = tempfile::Builder::new()
            .prefix("mt-")
            .tempdir_in("/tmp")
            .unwrap();
        let home = test_dir.path().canonicalize().unwrap();
        let test_host = home.join("misty-agents-test");
        let binary = crate::worker_fixture::tui();
        std::fs::create_dir(home.join(".misty")).unwrap();
        std::fs::create_dir(home.join("tmp")).unwrap();
        std::fs::create_dir(home.join("work")).unwrap();
        std::fs::copy(binary, home.join("misty-tui")).unwrap();
        std::fs::copy(executable, &test_host).unwrap();
        for mode in ["folder", "scratch"] {
            let status = Command::new(&test_host)
                .env_clear()
                .env("MISTY_TEST_MODE", mode)
                .env("HOME", &home)
                .env("MISTY_DATA_ROOT", &home)
                .env("MISTY_ISOLATED_TUI_TEST", &home)
                .env("TMPDIR", home.join("tmp"))
                .env("PATH", "/usr/bin:/bin")
                .env("SHELL", "/bin/sh")
                .env("LANG", "en_US.UTF-8")
                .current_dir(&home)
                .stdin(Stdio::null())
                .args([
                    "--ignored",
                    "--exact",
                    "terminals::tui::bundled_tui_opens_in_an_isolated_host_pty",
                    "--nocapture",
                ])
                .status()
                .unwrap();
            assert!(status.success());
        }
        return;
    }
    let home = PathBuf::from(std::env::var_os("MISTY_ISOLATED_TUI_TEST").unwrap());
    assert_eq!(executable, home.join("misty-agents-test"));
    assert_eq!(std::env::var_os("HOME").unwrap(), home);
    let use_scratch = std::env::var("MISTY_TEST_MODE").unwrap() == "scratch";
    let owner = TuiOwner {
        account: "test-account".into(),
        profile: "test".into(),
        window_id: "test-window".into(),
        space: None,
    };
    let project = if use_scratch {
        scratch(&owner).unwrap()
    } else {
        home.join("work")
    };
    let clients = Arc::new(Clients::default());
    let (tx, rx) = mpsc::channel();
    clients.insert_sink(
        7,
        Arc::new(move |event| {
            let _ = tx.send(event);
        }),
    );
    let terminals = Terminals::new(clients);
    let id = "tui-604f16ad-86c0-4fe6-bcec-002df55dbf3a";
    let given = vec![
        ("PATH".into(), "/usr/bin:/bin".into()),
        ("SHELL".into(), "/bin/sh".into()),
    ];
    let mut env = super::terminal_env(&given, &home);
    let program = prepare(&owner, &project, &mut env, &mut Vec::new()).unwrap();
    let socket = PathBuf::from(
        &env.iter()
            .find(|(name, _)| name == "HERDR_SOCKET_PATH")
            .unwrap()
            .1,
    );
    assert!(socket.starts_with(home.join(".misty/tui")));
    assert!(!socket.exists());
    // Do not preconfigure the workspace. Verify the first command reaches a
    // fresh pane without dismissing setup for each project and private folder.
    assert!(!socket.with_file_name("config.toml").exists());
    struct TestServer(Command);
    impl Drop for TestServer {
        fn drop(&mut self) {
            let _ = self.0.output();
        }
    }
    let run = |args: &[&str]| {
        let mut command = Command::new(&program);
        command
            .args(args)
            .current_dir(&project)
            .env_clear()
            .envs(env.iter().cloned())
            .stdin(Stdio::null());
        command
    };
    let stop = TestServer(run(&["server", "stop"]));
    let pane_list = || {
        let out = run(&["pane", "list"]).output().unwrap();
        if !out.status.success() {
            return vec![];
        }
        let payload: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        payload["result"]["panes"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    let pane_count = || pane_list().len();
    let request = |client: &str| OpenRequest {
        id: client.into(),
        account: None,
        window: "window-42".into(),
        folder: if use_scratch {
            PathBuf::new()
        } else {
            project.clone()
        },
        lent: Vec::new(),
        engine_folders: Vec::new(),
        env: given.clone(),
        cols: 100,
        rows: 32,
    };
    let info = terminals.open_tui(7, request(id), owner.clone()).unwrap();
    assert_eq!(info.folder.as_os_str().is_empty(), use_scratch);
    assert!(!terminals.subscribed(7, id));
    terminals.attach(7, id, None).unwrap();
    let mut output = Vec::new();
    let mut snapshot = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(18);
    let mut ended = false;
    let mut reattached = false;
    let mut label_restored = false;
    let mut pressed = false;
    let mut split = false;
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(HostEvent::TerminalOutput { bytes, .. }) => output.extend(bytes),
            Ok(HostEvent::TerminalSnapshot { ansi, .. }) => {
                if reattached {
                    snapshot = ansi;
                } else {
                    output.extend(ansi);
                }
            }
            Ok(HostEvent::TerminalState {
                custom_label: Some(label),
                ..
            }) if reattached => {
                label_restored = label == "Test session";
            }
            Ok(HostEvent::TerminalClosed { .. }) => {
                ended = true;
                break;
            }
            _ => {}
        }
        if !pressed
            && socket.exists()
            && output.len() > 1024
            && String::from_utf8_lossy(&output).contains("\x1b[?1049h")
            && terminals
                .read_text(id, 64)
                .is_ok_and(|text| text.trim().len() > 8)
            && pane_count() == 1
        {
            terminals.resize(id, 124, 36).unwrap();
            terminals
                .write(id, b"printf 'MISTY_%s\\n' READY\r".to_vec())
                .unwrap();
            pressed = true;
        }
        if pressed
            && !split
            && terminals
                .read_text(id, 64)
                .is_ok_and(|text| text.contains("MISTY_READY"))
        {
            terminals.write(id, vec![2]).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            terminals.write(id, vec![b'v']).unwrap();
            split = true;
        }
        if split && !reattached && pane_count() == 2 {
            let renamed = terminals
                .set_label(id, Some("Test session".into()))
                .unwrap();
            assert_eq!(renamed.custom_label.as_deref(), Some("Test session"));
            terminals.detach(7, id);
            assert!(!terminals.subscribed(7, id));
            // Only a new viewer's replay may satisfy the label assertion.
            while rx.try_recv().is_ok() {}
            let attached = terminals.attach(7, id, None).unwrap();
            assert_eq!(attached.custom_label, renamed.custom_label);
            reattached = true;
        }
        if reattached && !snapshot.is_empty() && label_restored {
            break;
        }
    }
    assert!(
        label_restored,
        "reconnecting must replay the private session label"
    );
    assert!(terminals
        .set_label(id, None)
        .unwrap()
        .custom_label
        .is_none());
    // Simulate the xterm ?2031 subscription. A report should repaint the
    // same client and retain both panes without a restart or a resize.
    let mut transitions = Vec::new();
    if reattached && !snapshot.is_empty() {
        let palette = include_str!("../../../packages/terminal-tui/src/app/misty_palette.rs");
        for (name, code) in [("light", 2), ("dark", 1)] {
            let colors = palette
                .split_once(&format!("fn {name}()"))
                .unwrap()
                .1
                .split_once('}')
                .unwrap()
                .0
                .lines()
                .filter_map(|line| line.split_once("Color::Rgb(")?.1.split_once(')'))
                .map(|(rgb, _)| format!(";2;{}", rgb.replace(", ", ";")))
                .collect::<Vec<_>>();
            terminals
                .write(id, format!("\x1b[?997;{code}n").into_bytes())
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(4);
            let mut frame = Vec::new();
            while Instant::now() < deadline {
                if let Ok(HostEvent::TerminalOutput { bytes, .. }) =
                    rx.recv_timeout(Duration::from_millis(200))
                {
                    frame.extend(bytes);
                    let text = String::from_utf8_lossy(&frame);
                    if colors.iter().filter(|color| text.contains(*color)).count() >= 3 {
                        transitions.push(name);
                        break;
                    }
                }
            }
            if transitions.last() != Some(&name) {
                eprintln!(
                    "No {name} repaint. Response: {:?}",
                    String::from_utf8_lossy(&frame)
                        .chars()
                        .take(480)
                        .collect::<String>()
                );
                break;
            }
        }
    }
    if !reattached {
        eprintln!("PTY status: {:?}", terminals.read_text(id, 64));
    }
    let mut focused = Vec::new();
    if reattached {
        for (x, y) in [(38, 8), (105, 28)] {
            let click = format!("\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m");
            terminals.write(id, click.into_bytes()).unwrap();
            std::thread::sleep(Duration::from_millis(180));
            if let Some(pane) = pane_list().iter().find(|pane| pane["focused"] == true) {
                focused.push(pane["pane_id"].as_str().unwrap().to_owned());
            }
        }
    }
    // Exercise the actual client CLI, with the same managed API socket, storage
    // and private config as the PTY. No commands are sent to any user session.
    let name = &env
        .iter()
        .find(|(key, _)| key == "HERDR_SESSION")
        .unwrap()
        .1;
    let checked = |args: &[&str]| {
        let command = run(args).output().unwrap();
        assert!(
            command.status.success(),
            "{args:?}: {:?}",
            String::from_utf8_lossy(&command.stderr)
        );
        String::from_utf8(command.stdout).unwrap()
    };
    let json =
        |args: &[&str]| -> serde_json::Value { serde_json::from_str(&checked(args)).unwrap() };
    let help = checked(&["--help"]);
    assert!(help.contains("misty-tui plugin") && help.contains("misty-tui terminal"));
    assert!(help.contains("HERDR_BIN_PATH"));
    let sessions = json(&["session", "list", "--json"]);
    let live = sessions["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == *name)
        .unwrap();
    assert_eq!(live["running"], true, "{live}");
    assert_eq!(
        live["socket_path"].as_str().unwrap(),
        socket.to_str().unwrap()
    );
    let data_dir = Path::new(live["session_dir"].as_str().unwrap());
    assert!(data_dir.starts_with(home.join(".misty/tui")));
    for role in ["client", "server"] {
        let log = std::fs::read_to_string(data_dir.join(format!("herdr-{role}.log"))).unwrap();
        assert!(log.contains("app.startup"), "missing {role} lifecycle log");
        assert!(!log.contains("MISTY_READY"));
    }
    let named = json(&["--session", name, "pane", "list"]);
    assert_eq!(named["result"]["panes"].as_array().unwrap().len(), 2);
    assert_eq!(json(&["status", "server", "--json"])["running"], true);
    assert!(json(&["plugin", "list", "--json"])["result"].is_object());
    let plugin = PathBuf::from(checked(&["plugin", "config-dir", "misty.fixture"]).trim());
    assert!(plugin.starts_with(home.join(".misty/tui")) && plugin.is_dir());
    // Only the fixture's manifest is linked. There is no installer, network
    // access or shell wrapper. The action simply creates a marker in its CWD.
    let fixture = project.join("plugin-fixture");
    std::fs::create_dir(&fixture).unwrap();
    std::fs::write(
        fixture.join("herdr-plugin.toml"),
        r#"id = "misty.fixture"
name = "Misty test fixture"
version = "0.1.0"
min_herdr_version = "0.9.0"
platforms = ["macos", "linux"]
[[actions]]
id = "mark"
title = "Test fixture"
contexts = ["workspace"]
command = ["/usr/bin/touch", "action-ran"]
"#,
    )
    .unwrap();
    let enabled = || {
        json(&["plugin", "list", "--plugin", "misty.fixture", "--json"])["result"]["plugins"][0]
            ["enabled"]
            .as_bool()
    };
    assert_eq!(enabled(), None);
    checked(&["plugin", "link", fixture.to_str().unwrap(), "--disabled"]);
    let action = ["plugin", "action", "invoke", "misty.fixture.mark"];
    assert_eq!(enabled(), Some(false));
    assert!(!run(&action).output().unwrap().status.success());
    let marker = fixture.join("action-ran");
    assert!(!marker.exists());
    checked(&["plugin", "enable", "misty.fixture"]);
    assert_eq!(enabled(), Some(true));
    checked(&action);
    let deadline = Instant::now() + Duration::from_secs(4);
    while !marker.exists() {
        assert!(
            Instant::now() < deadline,
            "Missing plugin marker. Logs: {}",
            checked(&["plugin", "log", "list", "--plugin", "misty.fixture"])
        );
        std::thread::sleep(Duration::from_millis(80));
    }
    assert!(checked(&["plugin", "log", "list", "--plugin", "misty.fixture"]).contains("mark"));
    checked(&["plugin", "disable", "misty.fixture"]);
    checked(&["server", "reload-config"]);
    let delete = run(&["session", "delete", name]).output().unwrap();
    assert!(
        !delete.status.success() && data_dir.exists(),
        "active state was deleted"
    );
    let listed = terminals.list();
    terminals.close(id);
    let panes = pane_count();
    let mut resumed = false;
    if panes == 2 {
        let new_id = "tui-2267ef52-7ff9-4ad1-971f-061fdc74b130";
        terminals
            .open_tui(7, request(new_id), owner.clone())
            .unwrap();
        terminals.attach(7, new_id, None).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            if terminals
                .read_text(new_id, 64)
                .is_ok_and(|text| text.contains("MISTY_READY"))
            {
                resumed = pane_count() == 2;
                break;
            }
            std::thread::sleep(Duration::from_millis(120));
        }
        terminals.close(new_id);
    }
    // Stopping the private Herdr server is different from detaching its
    // client. A fresh, explicit launch should recover the saved split layout,
    // start responsive shells and keep private project/plugin state scoped.
    let stopped = json(&["session", "stop", name, "--json"]);
    assert_eq!(stopped["stopped"], true);
    assert_eq!(stopped["session"]["running"], false);
    assert!(!socket.exists());
    let cold_id = "tui-22cb3641-1116-4ecb-8e12-6d924d5c7dfb";
    terminals
        .open_tui(7, request(cold_id), owner.clone())
        .unwrap();
    terminals.attach(7, cold_id, None).unwrap();
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut typed = false;
    loop {
        let frame = terminals.read_text(cold_id, 64).unwrap_or_default();
        if !typed && frame.trim().len() > 8 && pane_count() == 2 {
            terminals
                .write(
                    cold_id,
                    b"\"$HERDR_BIN_PATH\" pane list >/dev/null && printf 'RESTORED_%s\\n' READY\r"
                        .to_vec(),
                )
                .unwrap();
            typed = true;
        }
        if frame.contains("RESTORED_READY") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Cold restore failed: {} panes, typed={typed}, frame={frame:?}",
            pane_count()
        );
        std::thread::sleep(Duration::from_millis(120));
    }
    assert_eq!(pane_count(), 2);
    assert_eq!(enabled(), Some(false));
    checked(&["plugin", "unlink", "misty.fixture"]);
    assert_eq!(enabled(), None);
    assert!(marker.exists());
    assert_eq!(
        PathBuf::from(checked(&["plugin", "config-dir", "misty.fixture"]).trim()),
        plugin
    );
    terminals.close(cold_id);
    drop(stop);
    let sample = String::from_utf8_lossy(&output);
    assert!(
        info.created && !ended && reattached,
        "No live TUI screen, command sent={pressed}, split sent={split}, panes={panes}, ended={ended}. PTY response: {:?}",
        sample.chars().take(600).collect::<String>()
    );
    assert!(
        listed.is_empty(),
        "TUI clients cannot appear in shared inventories"
    );
    assert!(String::from_utf8_lossy(&snapshot).contains("\x1b[?1049h"));
    let snapshot_text = String::from_utf8_lossy(&snapshot);
    assert!(
        !snapshot_text.contains("\x1b[?1016$p"),
        "replay sent a stale mouse query to xterm"
    );
    assert!(
        !snapshot_text.contains("\x1b[c"),
        "replay sent a stale device query to xterm"
    );
    assert!(snapshot_text.ends_with("\x1b[?2031h\x1b[?996n"));
    assert_eq!(transitions, ["light", "dark"]);
    assert_eq!(focused.len(), 2);
    assert_ne!(
        focused[0], focused[1],
        "SGR mouse failed to change the focused pane"
    );
    assert!(
        resumed,
        "new client did not restore the original pane session"
    );
    assert_eq!(panes, 2);
    assert!(!socket.exists());
    if use_scratch {
        let shell = "mode-terminal-scratch-604f16ad-86c0-4fe6-bcec-002df55dbf3a";
        let request = OpenRequest {
            id: shell.into(),
            account: None,
            window: "window-42".into(),
            folder: PathBuf::new(),
            lent: Vec::new(),
            engine_folders: Vec::new(),
            env: vec![
                ("SHELL".into(), "/bin/sh".into()),
                ("PATH".into(), "/usr/bin:/bin".into()),
            ],
            cols: 100,
            rows: 32,
        };
        let info = terminals.open_tui(7, request, owner).unwrap();
        assert!(info.folder.as_os_str().is_empty() && terminals.list().is_empty());
        terminals.attach(7, shell, None).unwrap();
        let marker = project.join("scratch-check");
        terminals
            .write(
                shell,
                b"test \"$PWD\" = \"$HOME\" && printf 'OK' > scratch-check\r".to_vec(),
            )
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while std::fs::read(&marker).as_deref().ok() != Some(b"OK") {
            assert!(
                Instant::now() < deadline,
                "shell did not start in private workspace"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        #[cfg(target_os = "macos")]
        {
            std::fs::write(home.join("work/protected"), "private").unwrap();
            terminals.write(shell,b"if ! cat ../../../work/protected && ! touch ../../../work/other; then printf 'SAFE' > sandbox-check; fi\r".to_vec()).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            while !project.join("sandbox-check").exists() {
                assert!(
                    Instant::now() < deadline,
                    "outside scratch access was not denied"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(!home.join("work/other").exists());
        }
        terminals.close(shell);
    }
    println!(
        "{} received {} TUI bytes, replayed {} bytes, cold-restored two panes, checked scoped sessions, plugins, logs and settings, stopped the test server.",
        if use_scratch { "Scratch" } else { "Project" },
        output.len(),
        snapshot.len()
    );
}

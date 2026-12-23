#![cfg(any(target_os = "macos", target_os = "linux"))]
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use protocol::hub::Hub;
use protocol::process::SpawnRequest;
use protocol::{
    ClientKind, ClientMessage, CommandSpec, HostClient, HostEvent, Reply, SessionPaths, StdinMode,
    StopRuns,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Host {
    program: PathBuf,
    root: tempfile::TempDir,
    paths: SessionPaths,
    process: std::process::Child,
}

impl Host {
    fn start() -> Self {
        let session = format!("a-{:016x}", std::process::id());
        Self::start_in(tempfile::tempdir().unwrap(), &session)
    }

    fn start_in(root: tempfile::TempDir, session: &str) -> Self {
        let beside = std::env::current_exe().unwrap();
        let program = beside.parent().unwrap().join("misty-agents");
        std::fs::copy(env!("CARGO_BIN_EXE_misty-agents"), &program).unwrap();
        let paths = SessionPaths::new(&root.path().join(".misty"), "dev-test", session).unwrap();
        let process = std::process::Command::new(&program)
            .args(["host", "--session", session, "--channel", "dev-test"])
            .env("MISTY_DATA_ROOT", root.path())
            .spawn()
            .unwrap();
        let started = std::time::Instant::now();
        while !paths.client_socket.exists() {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the host never listened"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        Self {
            program,
            root,
            paths,
            process,
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_file(&self.program);
    }
}

static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn connect(paths: &SessionPaths) -> HostClient {
    HostClient::connect(&paths.client_socket, "test", ClientKind::App)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_host_program_runs_shells_processes_and_terminals_for_misty() {
    let _serial = SERIAL.lock().await;
    let mut host = Host::start();
    let client = connect(&host.paths).await;

    let workspace = host
        .root
        .path()
        .join("profile")
        .join("agent-workspaces")
        .join("a".repeat(64));
    let ran = client
        .request_within(
            ClientMessage::ShellRun {
                job: "job-1".into(),
                workspace: workspace.clone(),
                command: "echo from-the-host > note.txt && cat note.txt && ls /Users".into(),
                timeout_ms: 20_000,
                folder: None,
            },
            Duration::from_secs(40),
        )
        .await;
    if cfg!(target_os = "linux") {
        assert_eq!(
            ran,
            Err(protocol::HostError::Failed(
                "shell_unsupported_platform".into()
            )),
            "there is no sandbox for an agent's shell on Linux"
        );
        assert!(!workspace.join("note.txt").exists());
    } else {
        let Ok(Reply::Shell(ran)) = ran else {
            panic!("a shell run answers with its outcome");
        };
        assert_eq!(ran.stdout, "from-the-host\n");
        assert_ne!(
            ran.exit_code,
            Some(0),
            "the agent's shell still sees nothing else"
        );
        assert!(workspace.join("note.txt").exists());
    }

    let socket = host.paths.client_socket.clone();
    let hub = Hub::new(
        Arc::new(move || {
            let socket = socket.clone();
            Box::pin(async move { HostClient::connect(&socket, "test", ClientKind::App).await })
        }),
        Arc::new(|_| {}),
    );
    let mut child = hub
        .spawn(SpawnRequest {
            run_id: "run-1".into(),
            account: "acct".into(),
            spec: CommandSpec {
                program: "/bin/cat".into(),
                args: Vec::new(),
                env: vec![("PATH".into(), Some("/usr/bin:/bin".into()))],
                cwd: Some(std::env::temp_dir()),
                process_group: true,
                windows_hide_console: true,
                windows_kill_on_close: true,
            },
            stdin: StdinMode::Piped,
            kill_on_drop: true,
            grants: Vec::new(),
        })
        .await
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"{\"type\":\"user\"}\n").await.unwrap();
    stdin.shutdown().await.unwrap();
    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .await
        .unwrap();
    assert_eq!(out, "{\"type\":\"user\"}\n");
    assert!(child.wait().await.unwrap().success());

    let mut agent = hub
        .spawn(SpawnRequest {
            run_id: "run-api".into(),
            account: "acct".into(),
            spec: CommandSpec {
                program: "/bin/sh".into(),
                args: vec![
                    "-c".into(),
                    "misty ping && misty nonsense.method; echo \"code=$?\"".into(),
                ],
                env: vec![("PATH".into(), Some("/usr/bin:/bin".into()))],
                cwd: Some(std::env::temp_dir()),
                process_group: true,
                windows_hide_console: true,
                windows_kill_on_close: true,
            },
            stdin: StdinMode::Null,
            kill_on_drop: true,
            grants: Vec::new(),
        })
        .await
        .unwrap();
    let mut said = String::new();
    agent
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut said)
        .await
        .unwrap();
    let mut complaint = String::new();
    agent
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut complaint)
        .await
        .unwrap();
    assert!(said.contains("\"pong\": true"), "{said}{complaint}");
    assert!(said.contains("code=1"), "{said}");
    assert!(
        complaint.contains("there is no nonsense.method"),
        "{complaint}"
    );
    agent.wait().await.unwrap();

    let folder = tempfile::tempdir().unwrap();
    let mut events = client.events();
    client
        .request(ClientMessage::TerminalOpen {
            id: "t-1".into(),
            account: "acct".into(),
            window: "main".into(),
            folder: folder.path().to_path_buf(),
            lent: Vec::new(),
            engine_folders: Vec::new(),
            env: vec![
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("SHELL".into(), "/bin/zsh".into()),
            ],
            cols: 100,
            rows: 30,
        })
        .await
        .unwrap();
    let mut greeting = String::new();
    loop {
        match tokio::time::timeout(Duration::from_secs(2), events.recv()).await {
            Ok(Ok(HostEvent::TerminalOutput { bytes, .. })) => {
                greeting.push_str(&String::from_utf8_lossy(&bytes));
            }
            Ok(_) => {}
            Err(_) if !greeting.is_empty() => break,
            Err(_) => panic!("the shell never greeted"),
        }
    }
    client
        .request(ClientMessage::TerminalWrite {
            id: "t-1".into(),
            bytes: b"echo misty-$((6*7)) && curl --version >/dev/null && echo net-tools-ok\n"
                .to_vec(),
        })
        .await
        .unwrap();
    let mut seen = String::new();
    while !(seen.contains("misty-42") && seen.contains("net-tools-ok")) {
        let Ok(event) = tokio::time::timeout(Duration::from_secs(15), events.recv()).await else {
            panic!("the shell didn't answer: {seen:?}");
        };
        if let HostEvent::TerminalOutput { bytes, .. } = event.unwrap() {
            seen.push_str(&String::from_utf8_lossy(&bytes));
        }
    }
    let Reply::Info(info) = client.request(ClientMessage::Info).await.unwrap() else {
        panic!("info");
    };
    assert_eq!(info.terminals, 1);

    assert_eq!(
        client
            .request(ClientMessage::Stop {
                runs: StopRuns::End
            })
            .await
            .unwrap(),
        Reply::Stopping {
            runs: StopRuns::End
        }
    );
    let stopped = tokio::task::spawn_blocking(move || {
        let status = host.process.wait();
        (host, status)
    })
    .await
    .unwrap();
    host = stopped.0;
    assert!(stopped.1.unwrap().success());
    assert!(!Path::new(&host.paths.client_socket).exists());
}

async fn terminal_says(
    events: &mut tokio::sync::broadcast::Receiver<HostEvent>,
    wanted: &str,
) -> String {
    let mut seen = String::new();
    while !seen.contains(wanted) {
        let Ok(event) = tokio::time::timeout(Duration::from_secs(15), events.recv()).await else {
            panic!("the terminal never said {wanted}: {seen:?}");
        };
        match event {
            Ok(HostEvent::TerminalOutput { bytes, .. })
            | Ok(HostEvent::TerminalSnapshot { ansi: bytes, .. }) => {
                seen.push_str(&String::from_utf8_lossy(&bytes));
            }
            _ => {}
        }
    }
    seen
}

async fn read_line(out: &mut (impl tokio::io::AsyncRead + Unpin)) -> String {
    let mut line = Vec::new();
    let mut byte = [0_u8; 1];
    tokio::time::timeout(Duration::from_secs(15), async {
        while out.read_exact(&mut byte).await.is_ok() && byte[0] != b'\n' {
            line.push(byte[0]);
        }
    })
    .await
    .expect("no line came");
    String::from_utf8_lossy(&line).into_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_host_takes_over_running_processes_and_terminals_without_a_gap() {
    let _serial = SERIAL.lock().await;
    let mut host = Host::start();
    let old_pid = host.process.id();
    let socket = host.paths.client_socket.clone();
    let hub = Hub::new(
        Arc::new(move || {
            let socket = socket.clone();
            Box::pin(async move { HostClient::connect(&socket, "test", ClientKind::App).await })
        }),
        Arc::new(|_| {}),
    );
    let mut child = hub
        .spawn(SpawnRequest {
            run_id: "run-handoff".into(),
            account: "acct".into(),
            spec: CommandSpec {
                program: "/bin/sh".into(),
                args: vec!["-c".into(), "while read l; do echo \"got:$l\"; done".into()],
                env: vec![("PATH".into(), Some("/usr/bin:/bin".into()))],
                cwd: Some(std::env::temp_dir()),
                process_group: true,
                windows_hide_console: true,
                windows_kill_on_close: true,
            },
            stdin: StdinMode::Piped,
            kill_on_drop: true,
            grants: Vec::new(),
        })
        .await
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    stdin.write_all(b"one\n").await.unwrap();
    stdin.flush().await.unwrap();
    assert_eq!(read_line(&mut stdout).await, "got:one");

    let client = connect(&host.paths).await;
    let mut events = client.events();
    let folder = tempfile::tempdir().unwrap();
    client
        .request(ClientMessage::TerminalOpen {
            id: "t-h".into(),
            account: "acct".into(),
            window: "main".into(),
            folder: folder.path().to_path_buf(),
            lent: Vec::new(),
            engine_folders: Vec::new(),
            env: vec![
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("SHELL".into(), "/bin/sh".into()),
            ],
            cols: 80,
            rows: 24,
        })
        .await
        .unwrap();
    client
        .request(ClientMessage::TerminalWrite {
            id: "t-h".into(),
            bytes: b"echo before-$((20+1))\n".to_vec(),
        })
        .await
        .unwrap();
    terminal_says(&mut events, "before-21").await;

    assert_eq!(
        client
            .request(ClientMessage::Handoff {
                import_exe: Some(host.program.clone()),
            })
            .await
            .unwrap(),
        Reply::Done
    );
    let (back, status) = tokio::task::spawn_blocking(move || {
        let status = host.process.wait();
        (host, status)
    })
    .await
    .unwrap();
    host = back;
    assert!(status.unwrap().success());

    let started = std::time::Instant::now();
    let fresh = loop {
        if let Ok(client) =
            HostClient::connect(&host.paths.client_socket, "test", ClientKind::App).await
        {
            break client;
        }
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "the new host never listened"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_ne!(fresh.welcome().pid, old_pid);

    stdin.write_all(b"two\n").await.unwrap();
    stdin.flush().await.unwrap();
    assert_eq!(read_line(&mut stdout).await, "got:two");

    let mut events = fresh.events();
    fresh
        .request(ClientMessage::TerminalAttach {
            id: "t-h".into(),
            since_seq: Some(0),
        })
        .await
        .unwrap();
    terminal_says(&mut events, "before-21").await;
    fresh
        .request(ClientMessage::TerminalWrite {
            id: "t-h".into(),
            bytes: b"echo after-$((40+2))\n".to_vec(),
        })
        .await
        .unwrap();
    terminal_says(&mut events, "after-42").await;

    drop(stdin);
    let status = tokio::time::timeout(Duration::from_secs(15), child.wait())
        .await
        .expect("the process never ended")
        .unwrap();
    assert!(status.code().is_none() || status.success());
    fresh
        .request(ClientMessage::Stop {
            runs: StopRuns::End,
        })
        .await
        .unwrap();
    let started = std::time::Instant::now();
    while host.paths.client_socket.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the new host never stopped"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn another_computer_reaches_the_host_over_ssh_only_once_remote_control_is_on() {
    let _serial = SERIAL.lock().await;
    let host = Host::start();
    let ssh = host.root.path().join("fake-ssh");
    std::fs::write(
        &ssh,
        format!(
            "#!/bin/sh\nfor last; do :; done\nMISTY_DATA_ROOT='{}' exec /bin/sh -c \"$last\"\n",
            host.root.path().display()
        ),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let local = SessionPaths::new(
        Path::new("/elsewhere/.misty"),
        "dev-test",
        &host.paths.session,
    )
    .unwrap();

    let refused = protocol::remote::connect_with(&ssh, &local, "me@studio", "test").await;
    let Err(protocol::HostError::Denied(why)) = refused else {
        panic!("remote control starts off, so the bridge is refused");
    };
    assert!(why.contains("other devices"), "{why}");

    let app = connect(&host.paths).await;
    app.request(ClientMessage::Settings(protocol::HostSettingsPatch {
        remote_control: Some(true),
        ..Default::default()
    }))
    .await
    .unwrap();

    let remote = protocol::remote::connect_with(&ssh, &local, "me@studio", "test")
        .await
        .unwrap();
    assert_eq!(remote.client().welcome().session, host.paths.session);
    assert_eq!(
        remote.client().request(ClientMessage::Ping).await,
        Ok(Reply::Pong)
    );
    assert!(matches!(
        remote.client().request(ClientMessage::Info).await,
        Ok(Reply::Info(_))
    ));
    for closed in [
        ClientMessage::TerminalList,
        ClientMessage::ProcessList,
        ClientMessage::Stop {
            runs: StopRuns::End,
        },
    ] {
        assert!(
            matches!(
                remote.client().request(closed.clone()).await,
                Err(protocol::HostError::Denied(_))
            ),
            "{} must stay closed to other devices",
            closed.name()
        );
    }
    remote.close().await;
    assert!(matches!(
        protocol::remote::connect_with(&ssh, &local, "-oProxyCommand=x", "test").await,
        Err(protocol::HostError::Denied(_))
    ));
    assert_eq!(app.request(ClientMessage::Ping).await, Ok(Reply::Pong));
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_out_ends_the_hosts_session_and_what_it_runs_and_a_terminal_names_itself() {
    let _serial = SERIAL.lock().await;
    let mut host = Host::start();
    let client = connect(&host.paths).await;
    let socket = host.paths.client_socket.clone();
    let hub = Hub::new(
        Arc::new(move || {
            let socket = socket.clone();
            Box::pin(async move { HostClient::connect(&socket, "test", ClientKind::App).await })
        }),
        Arc::new(|_| {}),
    );
    let working = hub
        .spawn(SpawnRequest {
            run_id: "run-out".into(),
            account: "acct".into(),
            spec: CommandSpec {
                program: "/bin/sleep".into(),
                args: vec!["300".into()],
                env: vec![("PATH".into(), Some("/usr/bin:/bin".into()))],
                cwd: Some(std::env::temp_dir()),
                process_group: true,
                windows_hide_console: true,
                windows_kill_on_close: true,
            },
            stdin: StdinMode::Null,
            kill_on_drop: false,
            grants: Vec::new(),
        })
        .await
        .unwrap();
    let pid = working.id().unwrap() as i32;

    let folder = tempfile::tempdir().unwrap();
    let mut events = client.events();
    client
        .request(ClientMessage::TerminalOpen {
            id: "t-named".into(),
            account: "acct".into(),
            window: "main".into(),
            folder: folder.path().to_path_buf(),
            lent: Vec::new(),
            engine_folders: Vec::new(),
            env: vec![
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("SHELL".into(), "/bin/sh".into()),
            ],
            cols: 100,
            rows: 30,
        })
        .await
        .unwrap();
    client
        .request(ClientMessage::TerminalWrite {
            id: "t-named".into(),
            bytes: b"printf '\\033]2;misty-title\\007'; sleep 30\n".to_vec(),
        })
        .await
        .unwrap();
    let named = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(HostEvent::TerminalState { id, title, .. }) = events.recv().await {
                if id == "t-named" && title.as_deref() == Some("misty-title") {
                    return;
                }
            }
        }
    })
    .await;
    assert!(named.is_ok(), "the terminal never said its title");
    let Reply::Terminals(listed) = client.request(ClientMessage::TerminalList).await.unwrap()
    else {
        panic!("terminal list");
    };
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].title.as_deref(), Some("misty-title"));

    let answers = hub
        .close_after(vec![
            ClientMessage::HostSession(protocol::HostSessionRequest::End),
            ClientMessage::Stop {
                runs: StopRuns::End,
            },
        ])
        .await;
    assert_eq!(answers[0], Ok(Reply::Done));
    assert!(
        matches!(answers[1], Ok(Reply::Stopping { .. })),
        "{answers:?}"
    );
    let stopped = tokio::task::spawn_blocking(move || {
        let status = host.process.wait();
        (host, status)
    })
    .await
    .unwrap();
    host = stopped.0;
    assert!(stopped.1.unwrap().success());
    drop(working);
    let gone = std::time::Instant::now();
    while unsafe { libc::kill(pid, 0) } == 0 && gone.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_ne!(
        unsafe { libc::kill(pid, 0) },
        0,
        "the run ended with the host"
    );
    assert!(!Path::new(&host.paths.client_socket).exists());
    assert!(matches!(hub.client().await, Err(protocol::HostError::Gone)));
}

// A release build on macOS would put its key in the person's own keychain.
#[cfg(any(debug_assertions, target_os = "linux"))]
#[tokio::test(flavor = "multi_thread")]
async fn the_hosts_saved_session_is_still_there_after_a_restart() {
    use protocol::HostSessionRequest;

    let _serial = SERIAL.lock().await;
    let api_base = "http://127.0.0.1:9";
    let session = protocol::paths::session_name(api_base, "acct");
    let mut host = Host::start_in(tempfile::tempdir().unwrap(), &session);
    let client = connect(&host.paths).await;
    client
        .request(ClientMessage::HostSession(HostSessionRequest::Keep {
            api_base: api_base.into(),
            account: "acct".into(),
            access: "test-access".into(),
            refresh: "test-refresh".into(),
        }))
        .await
        .unwrap();
    client
        .request(ClientMessage::Stop {
            runs: StopRuns::End,
        })
        .await
        .unwrap();
    assert!(host.process.wait().unwrap().success());

    let root = std::mem::replace(&mut host.root, tempfile::tempdir().unwrap());
    drop(host);
    let host = Host::start_in(root, &session);
    let client = connect(&host.paths).await;
    let Ok(Reply::Session(state)) = client
        .request(ClientMessage::HostSession(HostSessionRequest::Status))
        .await
    else {
        panic!("the host says who it is signed in as");
    };
    assert!(state.signed_in);
    assert_eq!(state.account.as_deref(), Some("acct"));
}

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use misty_core::protocol::{
    ClientKind, ClientMessage, HostClient, HostError, HostEvent, HostFrame, Reply, Request,
    SessionPaths, StopRuns,
};

use crate::host::remote::peer::PeerPolicy;
use crate::host::server::{self, Host, Start};

struct Running {
    host: Arc<Host>,
    paths: SessionPaths,
    serving: std::thread::JoinHandle<()>,
    _lock: crate::host::server::Held,
    _root: tempfile::TempDir,
}

fn session_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "t-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

fn own_folder() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    exe.parent().unwrap().to_path_buf()
}

fn app_policy() -> PeerPolicy {
    PeerPolicy {
        folder: own_folder(),
        agents_exe: own_folder().join("misty-agents-not-this-one"),
        own_exe: own_folder().join("misty-agents-not-this-one"),
    }
}

fn tool_policy() -> PeerPolicy {
    PeerPolicy::for_this_program().unwrap()
}

fn start(policy: PeerPolicy) -> Running {
    start_as(policy, &session_name())
}

fn start_as(policy: PeerPolicy, session: &str) -> Running {
    let root = tempfile::tempdir().unwrap();
    let paths = SessionPaths::new(root.path(), "rel", session).unwrap();
    let Start::Serving(host, listener, lock) = server::start(paths.clone(), policy).unwrap() else {
        panic!("a fresh session folder had a host already");
    };
    let serving_host = host.clone();
    let serving = std::thread::spawn(move || serving_host.serve(listener));
    Running {
        host,
        paths,
        serving,
        _lock: lock,
        _root: root,
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn the_app_says_hello_pings_and_reads_the_host() {
    let running = start(app_policy());
    runtime().block_on(async {
        let client = HostClient::connect(&running.paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        assert_eq!(client.welcome().session, running.paths.session);
        assert_eq!(client.welcome().pid, std::process::id());
        assert_eq!(
            client.request(ClientMessage::Ping).await.unwrap(),
            Reply::Pong
        );
        let Reply::Info(info) = client.request(ClientMessage::Info).await.unwrap() else {
            panic!("info should answer with the host's info");
        };
        assert_eq!(info.session, running.paths.session);
        assert_eq!(client.welcome().host_version, info.host_version);
        // An invalid id exercises the request without starting a PTY.
        assert!(matches!(
            client
                .request(ClientMessage::TerminalScratchOpen {
                    id: "invalid".into(),
                    owner: misty_core::protocol::ScratchOwner {
                        account: "account".into(),
                        profile: "profile".into(),
                        window_id: "window".into(),
                        space: None,
                    },
                    window: "main".into(),
                    env: Vec::new(),
                    cols: 80,
                    rows: 24,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .await,
            Err(HostError::Denied(_))
        ));
        assert_eq!(info.clients, 1);
        assert_eq!(
            client.request(ClientMessage::TerminalList).await,
            Ok(Reply::Terminals(Vec::new()))
        );
        assert_eq!(
            client.request(ClientMessage::RunList).await,
            Ok(Reply::Runs(Vec::new()))
        );
        let Ok(Reply::Session(session)) = client
            .request(ClientMessage::HostSession(
                misty_core::protocol::HostSessionRequest::Status,
            ))
            .await
        else {
            panic!("the host should say whether it has a session");
        };
        assert!(!session.signed_in && !session.connected);
        let plain = tempfile::tempdir().unwrap();
        assert_eq!(
            client
                .request(ClientMessage::GitInfo {
                    path: plain.path().to_path_buf()
                })
                .await,
            Ok(Reply::Git(None))
        );
        assert!(matches!(
            client
                .request(ClientMessage::GitInfo {
                    path: PathBuf::from("relative")
                })
                .await,
            Err(HostError::Denied(_))
        ));
    });
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn the_host_writes_its_file_and_a_second_host_steps_aside() {
    let running = start(app_policy());
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&running.paths.info).unwrap()).unwrap();
    assert_eq!(file["pid"], std::process::id());
    assert_eq!(file["protocol"], misty_core::protocol::PROTOCOL_VERSION);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode(&running.paths.dir) & 0o777, 0o700);
        assert_eq!(mode(&running.paths.client_socket) & 0o077, 0);
        assert_eq!(mode(&running.paths.info) & 0o077, 0);
    }
    assert!(matches!(
        server::start(running.paths.clone(), app_policy()).unwrap(),
        Start::AlreadyRunning
    ));
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
    assert!(!running.paths.info.exists());
    assert!(!running.paths.client_socket.exists());
}

#[test]
fn stop_answers_tells_every_client_and_ends_the_host() {
    let running = start(app_policy());
    runtime().block_on(async {
        let watcher = HostClient::connect(&running.paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        let mut events = watcher.events();
        let stopper = HostClient::connect(&running.paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        assert_eq!(
            stopper
                .request(ClientMessage::Stop {
                    runs: StopRuns::Keep
                })
                .await
                .unwrap(),
            Reply::Stopping {
                runs: StopRuns::Keep
            }
        );
        let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(
            event,
            HostEvent::HostStopping { handoff: false, .. }
        ));
    });
    running.serving.join().unwrap();
    assert_eq!(running.host.stop_runs(), Some(StopRuns::Keep));
}

#[test]
fn the_session_tool_may_not_stop_a_running_host() {
    let running = start(tool_policy());
    assert!(crate::host::terminal::session::session_info(&running.paths).running);
    assert!(crate::host::terminal::session::stop_session(&running.paths, StopRuns::End).is_err());
    assert!(crate::host::terminal::session::session_info(&running.paths).running);
    assert_eq!(running.host.stop_runs(), None);
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn misty_agents_itself_may_only_ask_about_the_host() {
    let running = start(tool_policy());
    runtime().block_on(async {
        let client = HostClient::connect(&running.paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        assert_eq!(
            client.request(ClientMessage::Ping).await.unwrap(),
            Reply::Pong
        );
        assert!(matches!(
            client.request(ClientMessage::TerminalList).await,
            Err(HostError::Denied(_))
        ));
        assert!(matches!(
            client
                .request(ClientMessage::Stop {
                    runs: StopRuns::Keep
                })
                .await,
            Err(HostError::Denied(_))
        ));
    });
    assert_eq!(running.host.stop_runs(), None);
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn a_connection_that_never_says_hello_hears_nothing_and_is_closed() {
    let running = start(tool_policy());
    let mut stream =
        crate::host::terminal::ipc::connect_local_stream(&running.paths.client_socket).unwrap();
    // The deadline starts once macOS has checked the signature of the program that connects, which takes seconds for this
    // big test program while the other tests run.
    while running.host.clients_seen() == 0 {
        std::thread::sleep(Duration::from_millis(10));
    }
    running.host.broadcast(HostEvent::RunsChanged {
        running: 1,
        waiting: 0,
    });
    let began = std::time::Instant::now();
    let read = misty_core::protocol::wire::read_message::<_, HostFrame>(
        &mut stream,
        misty_core::protocol::wire::MAX_FRAME,
    );
    assert!(
        matches!(
            read,
            Err(misty_core::protocol::wire::FramingError::UnexpectedEof)
                | Err(misty_core::protocol::wire::FramingError::Io(_))
        ),
        "{read:?}"
    );
    let took = began.elapsed();
    assert!(
        took < server::HELLO_DEADLINE + Duration::from_secs(2),
        "{took:?}"
    );
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn a_bridge_is_let_in_only_while_control_from_other_devices_is_on() {
    use crate::host::remote::peer::PeerClass;
    assert!(server::admits(PeerClass::App, false));
    assert!(server::admits(PeerClass::Tool, false));
    assert!(!server::admits(PeerClass::Bridge, false));
    assert_eq!(server::admits(PeerClass::Bridge, true), cfg!(unix));
}

#[cfg(unix)]
#[test]
fn bridge_may_allows_terminal_read_for_subscribed_bridge_terminals_only() {
    let running = start(app_policy());
    let folder = tempfile::tempdir().unwrap();
    let client = 42_u64;
    let other_client = 99_u64;

    // Before opening/subscribing, bridge cannot read even a bridge-prefixed terminal.
    assert!(!running.host.bridge_may(
        client,
        &ClientMessage::TerminalRead {
            id: "bridge-1".into(),
            lines: 50,
        }
    ));

    // Open a bridge-* terminal owned by `client`.
    running
        .host
        .terminals()
        .open(
            client,
            crate::host::terminals::OpenRequest {
                id: "bridge-1".into(),
                account: None,
                window: "bridge".into(),
                folder: folder.path().to_path_buf(),
                lent: vec![(folder.path().to_path_buf(), true)],
                engine_folders: vec![folder.path().to_path_buf()],
                env: vec![],
                cols: 80,
                rows: 24,
                pixel_width: 0,
                pixel_height: 0,
            },
        )
        .unwrap();

    // Subscribed bridge client may read its bridge-* terminal.
    assert!(running.host.bridge_may(
        client,
        &ClientMessage::TerminalRead {
            id: "bridge-1".into(),
            lines: 50,
        }
    ));
    // Another unsubscribed bridge client may NOT read it.
    assert!(!running.host.bridge_may(
        other_client,
        &ClientMessage::TerminalRead {
            id: "bridge-1".into(),
            lines: 50,
        }
    ));

    // Non-bridge terminal is denied even if subscribed.
    running
        .host
        .terminals()
        .open(
            client,
            crate::host::terminals::OpenRequest {
                id: "desktop-1".into(),
                account: None,
                window: "main".into(),
                folder: folder.path().to_path_buf(),
                lent: vec![(folder.path().to_path_buf(), true)],
                engine_folders: vec![folder.path().to_path_buf()],
                env: vec![],
                cols: 80,
                rows: 24,
                pixel_width: 0,
                pixel_height: 0,
            },
        )
        .unwrap();
    assert!(!running.host.bridge_may(
        client,
        &ClientMessage::TerminalRead {
            id: "desktop-1".into(),
            lines: 50,
        }
    ));

    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn programs_outside_mistys_folder_are_refused() {
    let running = start(PeerPolicy {
        folder: PathBuf::from("/nowhere/misty"),
        agents_exe: PathBuf::from("/nowhere/misty/misty-agents"),
        own_exe: PathBuf::from("/nowhere/misty/misty-agents"),
    });
    runtime().block_on(async {
        let refused =
            HostClient::connect(&running.paths.client_socket, "test", ClientKind::App).await;
        assert!(refused.is_err());
    });
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn a_request_before_hello_closes_the_connection() {
    let running = start(app_policy());
    let mut stream =
        crate::host::terminal::ipc::connect_local_stream(&running.paths.client_socket).unwrap();
    misty_core::protocol::wire::write_message(
        &mut stream,
        &Request {
            req: 5,
            body: ClientMessage::Info,
        },
    )
    .unwrap();
    let frame: HostFrame = misty_core::protocol::wire::read_message(
        &mut stream,
        misty_core::protocol::wire::MAX_FRAME,
    )
    .unwrap();
    assert_eq!(
        frame,
        HostFrame::Reply {
            req: 5,
            result: Err(HostError::NoHello)
        }
    );
    assert!(misty_core::protocol::wire::read_message::<_, HostFrame>(
        &mut stream,
        misty_core::protocol::wire::MAX_FRAME
    )
    .is_err());
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn an_older_protocol_is_refused() {
    let running = start(app_policy());
    let mut stream =
        crate::host::terminal::ipc::connect_local_stream(&running.paths.client_socket).unwrap();
    misty_core::protocol::wire::write_message(
        &mut stream,
        &Request {
            req: 1,
            body: ClientMessage::Hello {
                protocol: 0,
                app_version: "old".into(),
                kind: ClientKind::App,
            },
        },
    )
    .unwrap();
    let frame: HostFrame = misty_core::protocol::wire::read_message(
        &mut stream,
        misty_core::protocol::wire::MAX_FRAME,
    )
    .unwrap();
    assert!(matches!(
        frame,
        HostFrame::Reply {
            req: 1,
            result: Err(HostError::Incompatible(_))
        }
    ));
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

fn hub_for(paths: &SessionPaths) -> Arc<misty_core::protocol::hub::Hub> {
    let socket = paths.client_socket.clone();
    misty_core::protocol::hub::Hub::new(
        Arc::new(move || {
            let socket = socket.clone();
            Box::pin(async move { HostClient::connect(&socket, "test", ClientKind::App).await })
        }),
        Arc::new(|_| {}),
    )
}

fn shell_spec(script: &str) -> misty_core::protocol::CommandSpec {
    misty_core::protocol::CommandSpec {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), script.into()],
        env: vec![("PATH".into(), Some("/usr/bin:/bin".into()))],
        cwd: Some(std::env::temp_dir()),
        process_group: true,
        windows_hide_console: true,
        windows_kill_on_close: true,
    }
}

#[test]
fn an_engine_process_runs_in_the_host_through_its_pipes() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let running = start(app_policy());
    runtime().block_on(async {
        let hub = hub_for(&running.paths);
        let mut child = hub
            .spawn(misty_core::protocol::process::SpawnRequest {
                run_id: "run-1".into(),
                account: "acct".into(),
                spec: shell_spec("read line; echo \"got:$line\"; echo oops >&2; exit 3"),
                stdin: misty_core::protocol::StdinMode::Piped,
                kill_on_drop: true,
                grants: Vec::new(),
            })
            .await
            .unwrap();
        assert!(child.id().is_some());
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(b"hello\n").await.unwrap();
        stdin.flush().await.unwrap();
        drop(stdin);
        let mut stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let mut out = String::new();
        let mut err = String::new();
        tokio::time::timeout(Duration::from_secs(10), async {
            stdout.read_to_string(&mut out).await.unwrap();
            stderr.read_to_string(&mut err).await.unwrap();
        })
        .await
        .unwrap();
        assert_eq!(out, "got:hello\n");
        assert_eq!(err, "oops\n");
        let status = tokio::time::timeout(Duration::from_secs(10), child.wait())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(status.code(), Some(3));
        assert!(child.id().is_none());
    });
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn a_killed_process_ends_with_its_group_and_lost_output_comes_back() {
    let running = start(app_policy());
    runtime().block_on(async {
        let hub = hub_for(&running.paths);
        let mut child = hub
            .spawn(misty_core::protocol::process::SpawnRequest {
                run_id: "run-2".into(),
                account: "acct".into(),
                spec: shell_spec("echo started; sleep 300 & wait"),
                stdin: misty_core::protocol::StdinMode::Null,
                kill_on_drop: false,
                grants: Vec::new(),
            })
            .await
            .unwrap();
        assert!(child.stdin.is_none());
        let mut first = [0_u8; 8];
        tokio::io::AsyncReadExt::read_exact(child.stdout.as_mut().unwrap(), &mut first)
            .await
            .unwrap();
        assert_eq!(&first, b"started\n");
        let client = hub.client().await.unwrap();
        let Reply::Processes(list) = client.request(ClientMessage::ProcessList).await.unwrap()
        else {
            panic!("the host lists its processes");
        };
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].run_id, "run-2");
        let key = child.key().to_owned();
        let mut events = client.events();
        child.kill().await.unwrap();
        assert!(child
            .try_wait()
            .unwrap()
            .is_some_and(|status| !status.success()));
        assert_eq!(
            client
                .request(ClientMessage::ProcessAttach {
                    process: key.clone(),
                    stdout_from: 0,
                    stderr_from: 0,
                })
                .await,
            Ok(Reply::Done)
        );
        let mut replayed = Vec::new();
        let mut exited = false;
        while !exited {
            match tokio::time::timeout(Duration::from_secs(5), events.recv())
                .await
                .unwrap()
                .unwrap()
            {
                HostEvent::ProcessOutput {
                    bytes, offset: 0, ..
                } => replayed.extend(bytes),
                HostEvent::ProcessExited { exit, .. } => {
                    assert_eq!(exit.signal, Some(9));
                    exited = !replayed.is_empty();
                }
                _ => {}
            }
        }
        assert_eq!(replayed, b"started\n");
    });
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn a_terminal_lives_in_the_host_and_reattaches_with_its_screen() {
    let running = start(app_policy());
    let folder = tempfile::tempdir().unwrap();
    runtime().block_on(async {
        let client = HostClient::connect(&running.paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        let mut events = client.events();
        let Reply::Terminal(opened) = client
            .request(ClientMessage::TerminalOpen {
                id: "t-1".into(),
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
                pixel_width: 0,
                pixel_height: 0,
            })
            .await
            .unwrap()
        else {
            panic!("a terminal opens");
        };
        assert!(opened.created && opened.running);
        client
            .request(ClientMessage::TerminalWrite {
                id: "t-1".into(),
                bytes: b"echo misty-$((40+2)); echo x > outside-$$.txt; echo nope > ~/misty-host-test.txt\n"
                    .to_vec(),
            })
            .await
            .unwrap();
        let mut seen = String::new();
        let mut expected = 0;
        while !seen.contains("misty-42") {
            match tokio::time::timeout(Duration::from_secs(10), events.recv())
                .await
                .unwrap()
                .unwrap()
            {
                HostEvent::TerminalOutput { id, seq, bytes } if id == "t-1" => {
                    assert_eq!(seq, expected);
                    expected += bytes.len() as u64;
                    seen.push_str(&String::from_utf8_lossy(&bytes));
                }
                _ => {}
            }
        }
        let again = HostClient::connect(&running.paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        let mut again_events = again.events();
        let Reply::Terminal(info) = again
            .request(ClientMessage::TerminalOpen {
                id: "t-1".into(),
                account: "acct".into(),
                window: "other".into(),
                folder: folder.path().to_path_buf(),
                lent: Vec::new(),
                engine_folders: Vec::new(),
                env: Vec::new(),
                cols: 80,
                rows: 24,
                pixel_width: 0,
                pixel_height: 0,
            })
            .await
            .unwrap()
        else {
            panic!("an open terminal is found again");
        };
        assert!(!info.created);
        assert_eq!(info.window, "other");
        again
            .request(ClientMessage::TerminalAttach {
                id: "t-1".into(),
                since_seq: None,
            })
            .await
            .unwrap();
        let snapshot = loop {
            if let HostEvent::TerminalSnapshot { ansi, .. } =
                tokio::time::timeout(Duration::from_secs(5), again_events.recv())
                    .await
                    .unwrap()
                    .unwrap()
            {
                break String::from_utf8_lossy(&ansi).into_owned();
            }
        };
        assert!(snapshot.contains("misty-42"));
        let home = std::env::var("HOME").unwrap();
        assert!(!std::path::Path::new(&home).join("misty-host-test.txt").exists());
        assert_eq!(
            again.request(ClientMessage::TerminalList).await.map(|reply| match reply {
                Reply::Terminals(list) => list.len(),
                _ => 0,
            }),
            Ok(1)
        );
        again
            .request(ClientMessage::TerminalClose { id: "t-1".into() })
            .await
            .unwrap();
        assert!(matches!(
            again
                .request(ClientMessage::TerminalWrite {
                    id: "t-1".into(),
                    bytes: b"x".to_vec(),
                })
                .await,
            Err(HostError::NotFound(_))
        ));
    });
    let written = std::fs::read_dir(folder.path())
        .unwrap()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().starts_with("outside-"));
    assert!(written, "the shell writes in its own folder");
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn a_runs_process_is_journaled_given_the_api_and_listed_with_its_notes() {
    use tokio::io::AsyncReadExt;
    let running = start(app_policy());
    runtime().block_on(async {
        let hub = hub_for(&running.paths);
        let mut child = hub
            .spawn(misty_core::protocol::process::SpawnRequest {
                run_id: "run-j".into(),
                account: "acct".into(),
                spec: shell_spec(
                    "echo \"api=$MISTY_HOST_API\"; echo \"token=${#MISTY_HOST_TOKEN}\"; echo \"path=$PATH\"",
                ),
                stdin: misty_core::protocol::StdinMode::Null,
                kill_on_drop: false,
                grants: Vec::new(),
            })
            .await
            .unwrap();
        hub.request(ClientMessage::RunNote {
            run_id: "run-j".into(),
            note: misty_core::protocol::RunNote::SessionId("sess-1".into()),
        })
        .await
        .unwrap();
        let mut out = String::new();
        let mut stdout = child.stdout.take().unwrap();
        tokio::time::timeout(Duration::from_secs(10), stdout.read_to_string(&mut out))
            .await
            .unwrap()
            .unwrap();
        child.wait().await.unwrap();
        let bin = running.paths.dir.join("bin");
        assert!(out.contains(&format!("api={}", running.paths.api_socket.display())), "{out}");
        assert!(out.contains("token=43"), "{out}");
        assert!(out.contains(&format!("path={}:/usr/bin:/bin", bin.display())), "{out}");
        assert_eq!(
            std::fs::read_link(bin.join("misty")).unwrap(),
            own_folder().join("misty-agents-not-this-one")
        );
        let Ok(Reply::Runs(runs)) = hub.request(ClientMessage::RunList).await else {
            panic!("the host should list its runs");
        };
        let run = runs.iter().find(|run| run.run_id == "run-j").unwrap();
        assert_eq!(run.state, misty_core::protocol::RunState::Exited);
        assert_eq!(run.session_id.as_deref(), Some("sess-1"));
        let logged = std::fs::read_to_string(running.paths.dir.join("runs/run-j/p0.stdout.log")).unwrap();
        assert_eq!(logged, out);
        hub.request(ClientMessage::RunForget {
            run_id: "run-j".into(),
        })
        .await
        .unwrap();
        let Ok(Reply::Runs(runs)) = hub.request(ClientMessage::RunList).await else {
            panic!("the host should list its runs");
        };
        assert!(runs.iter().all(|run| run.run_id != "run-j"));
    });
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

#[test]
fn runs_keep_going_without_misty_until_they_are_ended() {
    let running = start(app_policy());
    runtime().block_on(async {
        let hub = hub_for(&running.paths);
        for run_id in ["run-one", "run-two"] {
            let child = hub
                .spawn(misty_core::protocol::process::SpawnRequest {
                    run_id: run_id.into(),
                    account: "acct".into(),
                    spec: shell_spec("sleep 30"),
                    stdin: misty_core::protocol::StdinMode::Null,
                    kill_on_drop: false,
                    grants: Vec::new(),
                })
                .await
                .unwrap();
            std::mem::forget(child);
        }
        let Ok(Reply::Info(info)) = hub.request(ClientMessage::Info).await else {
            panic!("the host answers info");
        };
        assert_eq!(info.running, 2);
        drop(hub);
    });
    assert_eq!(running.host.runs().live_count(), (2, 0));
    runtime().block_on(async {
        let client = HostClient::connect(&running.paths.client_socket, "test", ClientKind::App)
            .await
            .unwrap();
        assert_eq!(
            client.request(ClientMessage::EndRuns).await.unwrap(),
            Reply::Done
        );
    });
    let started = std::time::Instant::now();
    while running.host.runs().live_count() != (0, 0) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "EndRuns left a run going"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(crate::host::terminal::session::session_info(&running.paths).running);
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

async fn server_that_answers_only_logout(seen: Arc<std::sync::Mutex<Vec<String>>>) -> String {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let seen = seen.clone();
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut chunk = [0_u8; 4096];
                while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
                    match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(read) => raw.extend_from_slice(&chunk[..read]),
                    }
                }
                let head = String::from_utf8_lossy(&raw).to_string();
                let path = head.split(' ').nth(1).unwrap_or("").to_owned();
                let authorization = head
                    .lines()
                    .filter_map(|line| line.split_once(':'))
                    .find(|(name, _)| name.trim().eq_ignore_ascii_case("authorization"))
                    .map(|(_, value)| value.trim().to_owned())
                    .unwrap_or_default();
                seen.lock().unwrap().push(format!("{path} {authorization}"));
                if path != "/api/logout" {
                    std::future::pending::<()>().await;
                }
                let body = "{\"status\":\"ok\"}";
                let reply = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    base
}

#[test]
fn signing_out_ends_the_hosts_own_session_on_the_server_and_misty_never_starts_it_again() {
    let runtime = runtime();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let base = runtime.block_on(server_that_answers_only_logout(seen.clone()));
    let origin = url::Url::parse(&base)
        .unwrap()
        .origin()
        .ascii_serialization();
    let running = start_as(
        app_policy(),
        &misty_core::protocol::paths::session_name(&origin, "acct-out"),
    );
    let socket = running.paths.client_socket.clone();
    let connects = Arc::new(AtomicU64::new(0));
    let counted = connects.clone();
    let hub = misty_core::protocol::hub::Hub::new(
        Arc::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            let socket = socket.clone();
            Box::pin(async move { HostClient::connect(&socket, "test", ClientKind::App).await })
        }),
        Arc::new(|_| {}),
    );
    let status = misty_core::protocol::HostSessionRequest::Status;
    runtime.block_on(async {
        assert_eq!(
            hub.request(ClientMessage::HostSession(
                misty_core::protocol::HostSessionRequest::Keep {
                    api_base: base.clone(),
                    account: "acct-out".into(),
                    access: "access-1".into(),
                    refresh: "refresh-1".into(),
                }
            ))
            .await,
            Ok(Reply::Done)
        );
        let Ok(Reply::Session(before)) = hub
            .request(ClientMessage::HostSession(status.clone()))
            .await
        else {
            panic!("the host should say whether it has a session");
        };
        assert!(before.signed_in);
        let answers = hub
            .close_after(vec![
                ClientMessage::HostSession(misty_core::protocol::HostSessionRequest::End),
                ClientMessage::HostSession(status),
                ClientMessage::Stop {
                    runs: StopRuns::End,
                },
            ])
            .await;
        assert_eq!(answers[0], Ok(Reply::Done));
        let Ok(Reply::Session(after)) = &answers[1] else {
            panic!("the host should say whether it has a session: {answers:?}");
        };
        assert!(!after.signed_in);
        assert!(answers[2].is_ok(), "{answers:?}");
    });
    running.serving.join().unwrap();
    runtime.block_on(async { tokio::time::sleep(Duration::from_millis(300)).await });
    assert_eq!(connects.load(Ordering::SeqCst), 1);
    assert!(seen
        .lock()
        .unwrap()
        .contains(&"/api/logout DPoP refresh-1".to_owned()));
    assert!(matches!(
        runtime.block_on(hub.client()),
        Err(HostError::Gone)
    ));
}

// Launched only by misty-server/scripts/test-background-host.sh. This is the
// actual server::start, IPC client, in-memory test vault and realtime loop.
// The Go fixture controls the loopback server and installs only fake CLIs.
#[cfg(unix)]
#[test]
#[ignore = "requires the local Misty Go server and disposable PostgreSQL harness"]
fn go_background_host_contract() {
    use misty_core::protocol::HostSessionRequest;
    use std::io::{BufRead, Write};
    let base = std::env::var("MISTY_FIXTURE_URL").unwrap();
    let url = url::Url::parse(&base).unwrap();
    assert_eq!(url.scheme(), "http");
    assert_eq!(url.host_str(), Some("127.0.0.1"));
    let account = std::env::var("MISTY_FIXTURE_USER").unwrap();
    let session =
        misty_core::protocol::paths::session_name(&url.origin().ascii_serialization(), &account);
    let running = start_as(app_policy(), &session);
    let mut lines = std::io::stdin().lock().lines();
    runtime().block_on(async {
        let app = hub_for(&running.paths);
        assert!(app
            .request(ClientMessage::Settings(
                misty_core::protocol::HostSettingsPatch {
                    remote_control: Some(true),
                    notices: Some(false),
                    sounds: Some(false),
                    ..Default::default()
                }
            ))
            .await
            .is_ok());
        assert_eq!(
            app.request(ClientMessage::RemoteControlGet).await,
            Ok(Reply::RemoteControl(true))
        );
        let proof = app
            .request(ClientMessage::HostSession(HostSessionRequest::Proof {
                method: "POST".into(),
                url: format!("{base}/me/sessions/host"),
                nonce: None,
            }))
            .await
            .unwrap();
        let Reply::Proof(signed) = proof else {
            panic!("host did not issue its proof")
        };
        println!("\nHOST_PROOF {signed}");
        std::io::stdout().flush().unwrap();
        let tokens: serde_json::Value =
            serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        let reply = app
            .close_after(vec![ClientMessage::HostSession(HostSessionRequest::Keep {
                api_base: base,
                account,
                access: tokens["access_token"].as_str().unwrap().into(),
                refresh: tokens["refresh_token"].as_str().unwrap().into(),
            })])
            .await;
        assert_eq!(reply, [Ok(Reply::Done)]);
    });
    for _ in 0..100 {
        if running.host.test_app_count() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(running.host.test_app_count(), 0);
    println!("HOST_NO_DESKTOP");
    std::io::stdout().flush().unwrap();
    assert_eq!(lines.next().unwrap().unwrap(), "stop");
    assert_eq!(running.host.test_app_count(), 0);
    running
        .host
        .request_stop(crate::host::terminal::shutdown::ShutdownReason::Unknown);
    running.serving.join().unwrap();
}

use std::io::Cursor;
use std::path::PathBuf;

use crate::messages::*;
use crate::wire::*;

fn round_trip<M>(message: &M) -> M
where
    M: serde::Serialize + for<'de> serde::Deserialize<'de>,
{
    let mut bytes = Vec::new();
    write_message(&mut bytes, message).unwrap();
    read_message(&mut Cursor::new(bytes), MAX_FRAME).unwrap()
}

fn tui_open() -> ClientMessage {
    ClientMessage::TerminalTuiOpen {
        id: "tui-d347b9da-651a-40d8-9adf-58ff119413dd".into(),
        owner: TuiOwner {
            account: "acct".into(),
            profile: "profile".into(),
            window_id: "window".into(),
            space: None,
        },
        window: "main".into(),
        folder: PathBuf::from("/tmp/thread"),
        engine_folders: Vec::new(),
        env: Vec::new(),
        cols: 80,
        rows: 24,
    }
}

fn agent_open() -> ClientMessage {
    ClientMessage::TerminalAgentOpen(TerminalAgentLaunch {
        id: "mode-terminal-agent-d347b9da-651a-40d8-9adf-58ff119413dd".into(),
        account: None,
        window: "main".into(),
        folder: PathBuf::from("/tmp/branch"),
        engine: TerminalAgent::Codex,
        program: PathBuf::from("/tools/codex"),
        engine_folders: Vec::new(),
        env: Vec::new(),
        cols: 80,
        rows: 24,
    })
}

fn gemini_open() -> ClientMessage {
    let ClientMessage::TerminalAgentOpen(mut launch) = agent_open() else {
        unreachable!();
    };
    launch.engine = TerminalAgent::Gemini;
    launch.program = PathBuf::from("/tools/gemini");
    ClientMessage::TerminalAgentOpen(launch)
}

fn catalog_open() -> ClientMessage {
    let ClientMessage::TerminalAgentOpen(mut launch) = agent_open() else {
        unreachable!();
    };
    launch.engine = TerminalAgent::Aider;
    launch.program = PathBuf::from("/tools/aider");
    ClientMessage::TerminalAgentOpen(launch)
}

fn measured_grid(open: bool) -> ClientMessage {
    let ClientMessage::TerminalTuiOpen {
        id,
        owner,
        window,
        folder,
        engine_folders,
        env,
        cols,
        rows,
    } = tui_open()
    else {
        unreachable!();
    };
    ClientMessage::tui_grid(
        id,
        cols,
        rows,
        open.then_some(TuiLaunch {
            owner,
            window,
            folder,
            engine_folders,
            env,
        }),
        Some(TerminalPixels {
            width: 640,
            height: 384,
        }),
    )
}

#[test]
fn measured_grids_are_limited_to_local_herdr_and_bounded_dimensions() {
    let pixels = TerminalPixels {
        width: 640,
        height: 384,
    };
    let id = "tui-d347b9da-651a-40d8-9adf-58ff119413dd";
    for (target, cols, rows, size) in [
        ("mode-terminal-private", 80, 24, pixels),
        ("bridge-private", 80, 24, pixels),
        (id, 1, 24, pixels),
        (id, 80, 251, pixels),
        (
            id,
            80,
            24,
            TerminalPixels {
                width: 0,
                height: 384,
            },
        ),
        (
            id,
            80,
            24,
            TerminalPixels {
                width: 640,
                height: u16::MAX,
            },
        ),
    ] {
        assert_eq!(
            ClientMessage::tui_grid(target.into(), cols, rows, None, Some(size)),
            ClientMessage::TerminalResize {
                id: target.into(),
                cols,
                rows
            }
        );
    }
    assert_eq!(
        measured_grid(true).into_cell_grid(),
        (tui_open(), Some(pixels))
    );
    assert_eq!(
        measured_grid(false).into_cell_grid(),
        (
            ClientMessage::TerminalResize {
                id: id.into(),
                cols: 80,
                rows: 24
            },
            Some(pixels)
        )
    );
}

#[test]
fn terminal_catalog_preserves_pre_catalog_hello_and_welcome_suffixes() {
    for peer in ["1.0.0", "1.0.0+desktop.build.47"] {
        let host = "2.0.0+worker.build.31";
        assert_eq!(desktop_welcome(host, peer), (host.to_owned(), false));
        assert_eq!(
            desktop_welcome(host, &with_tui_capability(peer)),
            (with_tui_capability(host), false)
        );
        // Partial or unrecognized markers never add authority to a connection.
        assert_eq!(
            desktop_welcome(host, &with_tui_capability(&with_terminal_catalog(peer))),
            (with_tui_capability(host), false)
        );
        for gemini in [false, true] {
            for pixels in [false, true] {
                let legacy = with_desktop_capabilities(peer, gemini, pixels);
                let previous = with_desktop_capabilities(host, gemini, pixels);
                assert_eq!(desktop_welcome(host, &legacy), (previous.clone(), false));
                let new = with_desktop_capabilities(&with_terminal_catalog(peer), gemini, pixels);
                assert_eq!(
                    desktop_welcome(host, &new),
                    (
                        with_desktop_capabilities(&with_terminal_catalog(host), gemini, pixels),
                        true
                    )
                );
                // A previous v2 host peels only its known suffixes and responds
                // using its own version, without reflecting unrecognized metadata.
                let base = without_tui_capability(&new)
                    .and_then(without_agent_capability)
                    .unwrap();
                let (_, old_gemini, old_pixels) = desktop_capabilities(base);
                assert_eq!(
                    with_desktop_capabilities(host, old_gemini, old_pixels),
                    previous
                );
                assert_eq!(
                    desktop_welcome(host, &new.replace("misty.catalog.1", "misty.catalog.2")),
                    (previous, false)
                );
            }
        }
    }
}

#[tokio::test]
async fn tui_negotiates_per_connection_and_keeps_older_v2_sessions_alive() {
    for (supports_tui, supports_agent, gemini, pixels, catalog) in [
        (false, false, false, false, false),
        (true, false, false, false, false),
        (true, true, false, false, false),
        (true, true, true, false, false),
        (true, true, false, true, false),
        (true, true, true, true, false),
        (true, true, false, false, true),
        (true, true, true, false, true),
        (true, true, false, true, true),
        (true, true, true, true, true),
    ] {
        let (mut server, stream) = tokio::io::duplex(4096);
        let serve = async {
            let hello: Request = read_message_async(&mut server, MAX_FRAME).await.unwrap();
            let ClientMessage::Hello { app_version, .. } = hello.body else {
                panic!("expected hello");
            };
            assert_eq!(
                app_version,
                "1.0.0+test.misty.catalog.1.misty.gemini.1.misty.pixels.1.misty.agent.1.misty.tui.1"
            );
            let welcome = Welcome {
                protocol: PROTOCOL_VERSION,
                host_version: if catalog {
                    with_desktop_capabilities(&with_terminal_catalog("1.0.0"), gemini, pixels)
                } else if supports_agent {
                    with_desktop_capabilities("1.0.0", gemini, pixels)
                } else if supports_tui {
                    with_tui_capability("1.0.0")
                } else {
                    "1.0.0".into()
                },
                session: "local".into(),
                pid: 123,
                started_at_ms: 0,
            };
            write_message_async(
                &mut server,
                &HostFrame::Reply {
                    req: hello.req,
                    result: Ok(Reply::Welcome(welcome)),
                },
            )
            .await
            .unwrap();
            let mut expected = Vec::new();
            if supports_tui {
                expected.push(if pixels {
                    measured_grid(true)
                } else {
                    tui_open()
                });
                let resize = measured_grid(false);
                expected.push(if pixels {
                    resize
                } else {
                    resize.into_cell_grid().0
                });
            }
            if supports_agent {
                expected.push(agent_open());
            }
            if gemini {
                expected.push(gemini_open());
            }
            if catalog {
                expected.push(catalog_open());
            }
            for body in expected {
                let request: Request = read_message_async(&mut server, MAX_FRAME).await.unwrap();
                assert_eq!(request.body, body);
                write_message_async(
                    &mut server,
                    &HostFrame::Reply {
                        req: request.req,
                        result: Ok(Reply::Done),
                    },
                )
                .await
                .unwrap();
            }
            // A legacy host must see no unfamiliar frame between hello and ping.
            let ping: Request = read_message_async(&mut server, MAX_FRAME).await.unwrap();
            assert_eq!(ping.body, ClientMessage::Ping);
            write_message_async(
                &mut server,
                &HostFrame::Reply {
                    req: ping.req,
                    result: Ok(Reply::Pong),
                },
            )
            .await
            .unwrap();
        };
        let run = async {
            let client = crate::HostClient::over(stream, "1.0.0+test", ClientKind::App)
                .await
                .unwrap();
            assert_eq!(client.welcome().host_version, "1.0.0");
            assert_eq!(client.supports_terminal_catalog(), catalog);
            assert_eq!(
                client.supports_current_desktop(),
                supports_tui && supports_agent && gemini && pixels && catalog
            );
            assert_eq!(
                client.supports_desktop_terminals(),
                supports_tui && supports_agent
            );
            let response = client.request(measured_grid(true)).await;
            if supports_tui {
                assert_eq!(response, Ok(Reply::Done));
                assert_eq!(client.request(measured_grid(false)).await, Ok(Reply::Done));
            } else {
                assert!(matches!(response, Err(HostError::Incompatible(_))));
            }
            let launch = client.request(agent_open()).await;
            if supports_agent {
                assert_eq!(launch, Ok(Reply::Done));
            } else {
                assert!(matches!(launch, Err(HostError::Incompatible(_))));
            }
            let launch = client.request(gemini_open()).await;
            if gemini {
                assert_eq!(launch, Ok(Reply::Done));
            } else {
                assert!(matches!(launch, Err(HostError::Incompatible(_))));
            }
            let launch = client.request(catalog_open()).await;
            if catalog {
                assert_eq!(launch, Ok(Reply::Done));
            } else {
                assert!(matches!(launch, Err(HostError::Incompatible(_))));
            }
            assert_eq!(client.request(ClientMessage::Ping).await, Ok(Reply::Pong));
        };
        tokio::join!(serve, run);
    }
}

#[test]
fn every_request_and_frame_survives_the_wire() {
    let requests = [
        ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            app_version: "0.1.0".into(),
            kind: ClientKind::App,
        },
        ClientMessage::TerminalOpen {
            id: "t1".into(),
            account: "acct".into(),
            window: "main".into(),
            folder: PathBuf::from("/tmp/thread"),
            lent: vec![(PathBuf::from("/Users/me/Docs"), true)],
            engine_folders: vec![PathBuf::from("/Users/me/.claude")],
            env: vec![("PATH".into(), "/usr/bin".into())],
            cols: 80,
            rows: 24,
        },
        tui_open(),
        ClientMessage::ProcessSpawn {
            process: "r1.1".into(),
            run_id: "r1".into(),
            account: "acct".into(),
            spec: CommandSpec {
                program: "claude".into(),
                args: vec!["-p".into()],
                env: vec![("A".into(), Some("1".into())), ("B".into(), None)],
                cwd: Some(PathBuf::from("/tmp")),
                process_group: true,
                windows_hide_console: true,
                windows_kill_on_close: false,
            },
            stdin: StdinMode::Piped,
            grants: vec![(PathBuf::from("/Users/me/site"), true)],
        },
        ClientMessage::Settings(HostSettingsPatch {
            sounds: Some(false),
            notices: Some(true),
            remote_control: None,
            agent_finished: Some(true),
            agent_needs_input: Some(false),
        }),
        ClientMessage::Stop {
            runs: StopRuns::Keep,
        },
        ClientMessage::EndRuns,
        ClientMessage::ShellRun {
            job: "j1".into(),
            workspace: PathBuf::from("/tmp/agent-workspaces/abc"),
            command: "ls".into(),
            timeout_ms: 120_000,
            folder: Some((PathBuf::from("/Users/me/Docs"), false)),
        },
        ClientMessage::ShellCancel { job: "j1".into() },
        ClientMessage::ProcessAttach {
            process: "r1.1".into(),
            stdout_from: 10,
            stderr_from: 0,
        },
        ClientMessage::ProcessForget {
            process: "r1.1".into(),
        },
    ];
    for (req, body) in requests.into_iter().enumerate() {
        let request = Request {
            req: req as u64,
            body,
        };
        assert_eq!(round_trip(&request), request);
    }
    let frames = [
        HostFrame::Reply {
            req: 7,
            result: Ok(Reply::Pong),
        },
        HostFrame::Reply {
            req: 8,
            result: Err(HostError::Unsupported("terminals".into())),
        },
        HostFrame::Reply {
            req: 9,
            result: Ok(Reply::Shell(ShellResult {
                exit_code: Some(0),
                stdout: "hi\n".into(),
                stderr: String::new(),
                timed_out: false,
                truncated: false,
                shared_folder: Some("shared-folder".into()),
            })),
        },
        HostFrame::Event(HostEvent::ProcessExited {
            process: "r1.1".into(),
            exit: ProcessExit {
                code: None,
                signal: Some(9),
            },
            stdout_len: 100,
            stderr_len: 3,
        }),
        HostFrame::Event(HostEvent::ProcessOutput {
            process: "r1.1".into(),
            stream: Stream::Stderr,
            offset: 42,
            bytes: vec![0, 159, 255],
        }),
        HostFrame::Event(HostEvent::TerminalState {
            id: "t1".into(),
            agent: Some("claude".into()),
            state: AgentState::Blocked,
            title: None,
            cwd: Some(PathBuf::from("/tmp")),
            custom_label: Some("Build".into()),
            resume_command: Some(vec!["claude".into(), "--resume".into(), "abc".into()]),
        }),
    ];
    for frame in frames {
        assert_eq!(round_trip(&frame), frame);
    }
}

#[test]
fn oversized_frames_are_refused_before_reading_them() {
    let mut bytes = ((MAX_FRAME + 1) as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(&[0; 8]);
    match read_message::<_, Request>(&mut Cursor::new(bytes), MAX_FRAME) {
        Err(FramingError::Oversized { claimed, max }) => {
            assert_eq!(claimed, MAX_FRAME + 1);
            assert_eq!(max, MAX_FRAME);
        }
        other => panic!("expected an oversized frame, got {other:?}"),
    }
}

#[test]
fn trailing_bytes_in_a_frame_are_refused() {
    let mut payload = Vec::new();
    write_message(
        &mut payload,
        &Request {
            req: 1,
            body: ClientMessage::Ping,
        },
    )
    .unwrap();
    let inner = payload[4..].to_vec();
    let mut padded = inner.clone();
    padded.push(0);
    let mut bytes = (padded.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(&padded);
    assert!(matches!(
        read_message::<_, Request>(&mut Cursor::new(bytes), MAX_FRAME),
        Err(FramingError::Bincode(_))
    ));
}

#[test]
fn a_cut_frame_is_an_unexpected_end() {
    let mut bytes = Vec::new();
    write_message(
        &mut bytes,
        &Request {
            req: 1,
            body: ClientMessage::Info,
        },
    )
    .unwrap();
    bytes.pop();
    assert!(matches!(
        read_message::<_, Request>(&mut Cursor::new(bytes), MAX_FRAME),
        Err(FramingError::UnexpectedEof)
    ));
}

#[tokio::test]
async fn the_async_framing_matches_the_blocking_one() {
    let request = Request {
        req: 9,
        body: ClientMessage::TerminalWrite {
            id: "t".into(),
            bytes: b"ls\r".to_vec(),
        },
    };
    let mut written = Vec::new();
    write_message_async(&mut written, &request).await.unwrap();
    let mut blocking = Vec::new();
    write_message(&mut blocking, &request).unwrap();
    assert_eq!(written, blocking);
    let read: Request = read_message_async(&mut written.as_slice(), MAX_FRAME)
        .await
        .unwrap();
    assert_eq!(read, request);
}

#[test]
fn only_the_same_protocol_is_compatible() {
    assert_eq!(
        check_client_version(PROTOCOL_VERSION),
        VersionCheck::Compatible
    );
    assert!(matches!(
        check_client_version(0),
        VersionCheck::Incompatible(_)
    ));
    assert!(matches!(
        check_client_version(PROTOCOL_VERSION + 1),
        VersionCheck::Incompatible(_)
    ));
}

#[test]
fn long_requests_are_marked() {
    assert!(ClientMessage::Stop {
        runs: StopRuns::End
    }
    .is_long());
    assert!(!ClientMessage::Ping.is_long());
    assert_eq!(ClientMessage::Ping.name(), "ping");
    let send = ClientMessage::EngineSend {
        session: "s".into(),
        run_id: "r".into(),
        input: "{}".into(),
        client_message_id: "c".into(),
        skills: vec![],
    };
    assert!(send.is_slow());
    assert_eq!(send.name(), "engine.send");
    assert!(!ClientMessage::EngineList.is_slow());
}

#[test]
fn a_frame_too_big_for_the_other_side_is_refused_before_it_is_sent() {
    let mut bytes = Vec::new();
    let refused = write_message(
        &mut bytes,
        &HostFrame::Event(HostEvent::TerminalSnapshot {
            id: "t".into(),
            seq: 0,
            ansi: vec![b'x'; MAX_FRAME + 1],
        }),
    );
    assert!(matches!(refused, Err(FramingError::Oversized { .. })));
    assert!(bytes.is_empty());
    assert!(encode_frame(&ClientMessage::TerminalWrite {
        id: "t".into(),
        bytes: vec![b'x'; MAX_FRAME - 64],
    })
    .is_ok());
}

#[cfg(unix)]
#[tokio::test]
async fn legacy_host_only_receives_a_handoff_for_its_own_session() {
    use crate::{HostClient, SessionPaths};
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut paths = SessionPaths::new(root.path(), "dev", "account").unwrap();
    paths.client_socket = root.path().join("host.sock");
    let listener = tokio::net::UnixListener::bind(&paths.client_socket).unwrap();
    let program = root.path().join("misty-agents");

    for session in ["another", "account"] {
        let server = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            let hello: Request = read_message_async(&mut stream, MAX_FRAME).await.unwrap();
            assert!(matches!(
                hello.body,
                ClientMessage::Hello {
                    protocol: 1,
                    kind: ClientKind::App,
                    ..
                }
            ));
            let welcome = Welcome {
                protocol: 1,
                host_version: "same".into(),
                session: session.into(),
                pid: 123,
                started_at_ms: 0,
            };
            write_message_async(
                &mut stream,
                &HostFrame::Reply {
                    req: hello.req,
                    result: Ok(Reply::Welcome(welcome)),
                },
            )
            .await
            .unwrap();
            let next = read_message_async::<_, Request>(&mut stream, MAX_FRAME).await;
            if session != paths.session {
                assert!(matches!(next, Err(FramingError::UnexpectedEof)));
                return;
            }
            let request = next.unwrap();
            assert_eq!(
                request.body,
                ClientMessage::Handoff {
                    import_exe: Some(program.clone())
                }
            );
            write_message_async(
                &mut stream,
                &HostFrame::Reply {
                    req: request.req,
                    result: Ok(Reply::Done),
                },
            )
            .await
            .unwrap();
        };
        let (result, ()) = tokio::join!(HostClient::handoff_v1(&paths, "same", &program), server);
        assert_eq!(result.is_ok(), session == paths.session);
    }
}

#[test]
fn remote_turn_ack_and_run_info_round_trip_structured_fields() {
    let ack = Reply::RemoteTurnAck {
        session: "sess-1".into(),
        run_id: "run-1".into(),
        accepted: true,
        message: None,
        request_id: Some("req-1".into()),
        outcome: Some("started".into()),
    };
    let encoded = encode_frame(&HostFrame::Reply {
        req: 1,
        result: Ok(ack.clone()),
    })
    .unwrap();
    let decoded: HostFrame =
        read_message(&mut encoded.as_slice(), MAX_FRAME).unwrap();
    assert_eq!(
        decoded,
        HostFrame::Reply {
            req: 1,
            result: Ok(ack),
        }
    );

    let legacy_run_json = serde_json::json!({
        "run_id": "run-old",
        "state": "Interrupted",
        "engine": "claude",
        "agent": null,
        "session_id": "s1",
        "request": null,
        "processes": [],
        "exit": null,
        "resumed": false,
        "started_at_ms": 42
    });
    let info: RunInfo = serde_json::from_value(legacy_run_json).unwrap();
    assert_eq!(info.request_id, None);
    assert!(!info.needs_review);
}

#[test]
fn an_older_host_still_understands_hello_and_handoff() {
    let number = |body: &ClientMessage| {
        bincode::serde::encode_to_vec(body, bincode::config::standard()).unwrap()[0]
    };
    let hello = ClientMessage::Hello {
        protocol: 1,
        app_version: "1".into(),
        kind: ClientKind::App,
    };
    assert_eq!(number(&hello), 0);
    assert_eq!(number(&ClientMessage::Handoff { import_exe: None }), 28);
}

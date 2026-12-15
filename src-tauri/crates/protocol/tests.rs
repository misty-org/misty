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
        ClientMessage::ProcessSpawn {
            process: "r1.1".into(),
            run_id: "r1".into(),
            account: "acct".into(),
            thread: Some(ThreadRef {
                space: "s".into(),
                channel: "c".into(),
                thread: "t".into(),
            }),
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
        ClientMessage::LeasesKept {
            threads: vec!["t1".into()],
        },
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

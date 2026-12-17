//! Test-only peer of a disposable misty-agents host. The browser selects
//! fixed keys only, and receives the actual native PTY bytes. This follows
//! crates/agents/tests/terminal_recovery.rs but never uses a desktop profile.
use protocol::{ClientKind, ClientMessage as Msg, HostClient, Reply, SessionPaths, TuiOwner};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SESSION: &str = "a-123456789abc0001";
const CHANNEL: &str = "dev-test";
const ID: &str = "tui-fef09c57-afdc-4dd1-b7eb-f24901d85902";

fn main() {
    let exe = std::env::current_exe().unwrap();
    if exe.file_name().unwrap() == "scratch-client" {
        let path = std::env::var_os("MISTY_TTY_FIXTURE").unwrap();
        let root = PathBuf::from(path);
        assert_eq!(exe, root.join("scratch-client"));
        assert_eq!(std::env::current_dir().unwrap(), root);
        assert_eq!(root.parent(), Some(Path::new("/private/tmp")));
        assert!(root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("mtr-"));
        assert_eq!(protocol::paths::misty_root().unwrap(), root.join(".misty"));
        assert_eq!(std::env::var_os("HOME").unwrap(), root);
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(exercise(&root));
        return;
    }

    // PeerPolicy requires the client and both workers in the same directory.
    // Never overwrite a binary in Cargo's deps directory to make that happen.
    let tmp = tempfile::Builder::new()
        .prefix("mtr-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let host = exe.with_file_name("misty-agents");
    let tui = host.with_file_name("misty-tui");
    assert!(
        std::fs::symlink_metadata(&tui).is_ok_and(|f| f.is_file() && f.len() > 0),
        "stage the desktop misty-tui beside {}",
        host.display()
    );
    std::fs::copy(&host, root.join("misty-agents")).unwrap();
    std::fs::copy(tui, root.join("misty-tui")).unwrap();
    std::fs::copy(exe, root.join("scratch-client")).unwrap();
    let result = Command::new(root.join("scratch-client"))
        .env_clear()
        .env("HOME", &root)
        .env("MISTY_DATA_ROOT", &root)
        .env("MISTY_TTY_FIXTURE", &root)
        .env("TMPDIR", &root)
        .env("SHELL", "/bin/sh")
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "en_US.UTF-8")
        .env("USER", "fixture")
        .env("LOGNAME", "fixture")
        .current_dir(&root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .status()
        .unwrap();
    // A failed assertion must not strand the fixture's detached server.
    let mut stopped = false;
    if let Ok(entries) = std::fs::read_dir(root.join(".misty/tui")) {
        for entry in entries.flatten() {
            if !entry.file_type().unwrap().is_dir() {
                continue;
            }
            let socket = entry.path().join("a.sock");
            if !socket.exists() {
                continue;
            }
            let session = format!("misty-{}", entry.file_name().to_string_lossy());
            stopped = Command::new(root.join("misty-tui"))
                .env_clear()
                .env("HOME", &root)
                .env("PATH", "/usr/bin:/bin")
                .env("HERDR_SESSION", &session)
                .env("HERDR_MANAGED_SESSION", &session)
                .env("HERDR_SOCKET_PATH", &socket)
                .env("HERDR_MANAGED_SOCKET_PATH", &socket)
                .env("HERDR_CONFIG_PATH", entry.path().join("config.toml"))
                .current_dir(&root)
                .args(["server", "stop"])
                .output()
                .is_ok_and(|out| out.status.success());
        }
    }
    assert!(result.success());
    assert!(stopped, "the private server should outlive its clients");
}

struct Host(Child);

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn start(root: &Path) -> (Host, HostClient) {
    let paths = SessionPaths::new(&root.join(".misty"), CHANNEL, SESSION).unwrap();
    let mut host = Host(
        Command::new(root.join("misty-agents"))
            .args(["host", "--session", SESSION, "--channel", CHANNEL])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(host.0.try_wait().unwrap().is_none(), "host exited early");
        if let Ok(client) = HostClient::connect(&paths.client_socket, "test", ClientKind::App).await
        {
            assert_eq!(client.welcome().pid, host.0.id());
            return (host, client);
        }
        assert!(Instant::now() < deadline, "host did not become ready");
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}

async fn open(client: &HostClient, id: &str) {
    let opened = client
        .request(Msg::TerminalTuiOpen {
            id: id.into(),
            owner: TuiOwner {
                account: "test".into(),
                profile: "test".into(),
                window_id: "window".into(),
                space: Some("space".into()),
            },
            window: "window".into(),
            folder: PathBuf::new(),
            engine_folders: vec![],
            env: vec![
                ("SHELL".into(), "/bin/sh".into()),
                ("PATH".into(), "/usr/bin:/bin".into()),
                (
                    protocol::TUI_KEYBOARD_ENV.into(),
                    protocol::TUI_KEYBOARD_V1.into(),
                ),
            ],
            cols: 110,
            rows: 30,
        })
        .await
        .unwrap();
    assert!(
        matches!(opened, Reply::Terminal(info) if info.created && info.folder.as_os_str().is_empty())
    );
    assert_eq!(
        client.request(Msg::TerminalList).await.unwrap(),
        Reply::Terminals(vec![])
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let screen = client
            .request(Msg::TerminalRead {
                id: id.into(),
                lines: 40,
            })
            .await
            .unwrap();
        if matches!(screen, Reply::TerminalText { text, .. } if text.contains("fixture$") && text.contains("spaces") && text.contains("agents"))
        {
            break;
        }
        assert!(Instant::now() < deadline, "Herdr never drew the terminal");
        tokio::time::sleep(Duration::from_millis(70)).await;
    }
    // Model a cold WebKit mount. No viewer subscription, keystrokes or
    // responses until after the native 250 ms terminal query deadline.
    tokio::time::sleep(Duration::from_millis(350)).await;
    client
        .request(Msg::TerminalAttach {
            id: id.into(),
            since_seq: None,
        })
        .await
        .unwrap();
}

async fn exercise(root: &Path) {
    let (host, client) = start(root).await;

    // Scratch key SHA-256(["test","test","space"])[..32] as in
    // terminal_tui.rs. Let the host verify the owner and mode normally.
    let scratch = root.join(".misty/terminal-scratch/a0b545d2038052ee6be80285bca2537b");
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&scratch)
        .unwrap();
    std::fs::write(
        scratch.join(".profile"),
        // First tab uses legacy input. The second asks for flags 11, as
        // in Herdr's grouped_release_is_encoded_once. Without REPORT_ALL
        // Ghostty suppresses Tab and Backspace releases for compatibility.
        // Echo control bytes visibly, with no interactive shell evaluation.
        // The second tab requests a steady underline cursor, then draws
        // one red RGBA pixel in a fixed cell,
        // as in Herdr src/server/headless/tests/pane_graphics.rs.
        r"test -z ${MISTY_HERDR_KEYBOARD+x} || exit 73
stty raw -echo
if test -f .legacy-started; then
    printf '\033[>11u\0337\033[7;8H\033_Ga=T,f=32,t=d,i=7,p=3,s=1,v=1,c=1,r=1,q=2;/wAA/w==\033\\\0338\033[4 qfixture$ enhanced '
else
    : >.legacy-started
    printf 'fixture$ legacy '
fi
exec /bin/cat -vt
",
    )
    .unwrap();
    let mut events = client.events();
    open(&client, ID).await;
    use std::io::{BufRead, Read, Write};
    use tokio::sync::broadcast::error::TryRecvError;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(16);
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut input = stdin.lock();
        loop {
            let mut line = String::new();
            if input.by_ref().take(16).read_line(&mut line).is_err() || !line.ends_with('\n') {
                break;
            }
            let line = line.trim_end_matches(['\n', '\r']).to_owned();
            if tx.blocking_send(line).is_err() {
                break;
            }
        }
    });
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut carry = Vec::new();
    writeln!(out, "ready").unwrap();
    out.flush().unwrap();
    'bridge: while let Ok(Some(cmd)) =
        tokio::time::timeout(Duration::from_secs(60), rx.recv()).await
    {
        let bytes: &[u8] = match cmd.as_str() {
            "read" => {
                loop {
                    match events.try_recv() {
                        Ok(protocol::HostEvent::TerminalOutput { id, bytes, .. }) if id == ID => {
                            carry.extend(bytes)
                        }
                        Ok(protocol::HostEvent::TerminalSnapshot { id, ansi, .. }) if id == ID => {
                            carry = ansi
                        }
                        Ok(_) => {}
                        Err(TryRecvError::Empty) => break,
                        Err(_) => break 'bridge,
                    }
                }
                let frame = redact_titles(&mut carry);
                let mut line = String::with_capacity(frame.len() * 2 + 7);
                line.push_str("frame:");
                use std::fmt::Write as _;
                for b in frame {
                    write!(line, "{b:02x}").unwrap();
                }
                if writeln!(out, "{line}").and_then(|_| out.flush()).is_err() {
                    break;
                }
                continue;
            }
            "detach" => {
                client
                    .request(Msg::TerminalDetach { id: ID.into() })
                    .await
                    .unwrap();
                carry.clear();
                writeln!(out, "detached").unwrap();
                out.flush().unwrap();
                continue;
            }
            "attach" => {
                events = client.events();
                client
                    .request(Msg::TerminalAttach {
                        id: ID.into(),
                        since_seq: None,
                    })
                    .await
                    .unwrap();
                writeln!(out, "attached").unwrap();
                out.flush().unwrap();
                continue;
            }
            "dark-theme" => b"\x1b[?997;1n",
            "light-theme" => b"\x1b[?997;2n",
            "ctrl-tab" => b"\x1b[9;5u\x1b[9;5:3u",
            "commit-text" => b"z",
            "ctrl-erase" => b"\x1b[127;5u\x1b[127;5:3u",
            "prefix" => b"\x1b[98;5u\x1b[98;5:3u",
            "help" => b"?\x1b[47:63;2:3u",
            "escape" => b"\x1b[27;1u\x1b[27;1:3u",
            "new" => b"c\x1b[99;1:3u",
            "enter" => b"\r",
            "first" => b"\x1b[49;1:1;49u\x1b[49;1:3u",
            "quit" => break,
            _ => panic!("Unknown fixture key"),
        };
        if client
            .request(Msg::TerminalWrite {
                id: ID.into(),
                bytes: bytes.into(),
            })
            .await
            .is_err()
        {
            break;
        }
    }
    let _ = client.request(Msg::TerminalClose { id: ID.into() }).await;
    drop(host);
}

// macOS OSC window title contains the machine's hostname even when the
// scratch prompt is synthetic. Keep partial sequences until a full title.
fn redact_titles(bytes: &mut Vec<u8>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut offset = 0;
    while offset < bytes.len() {
        let rest = &bytes[offset..];
        if rest[0] == 0x1b {
            if [b"\x1b]0;", b"\x1b]1;", b"\x1b]2;"]
                .iter()
                .any(|p| p.starts_with(rest))
            {
                break;
            }
            if rest.len() >= 4
                && rest[1] == b']'
                && matches!(rest[2], b'0'..=b'2')
                && rest[3] == b';'
            {
                let Some(end) =
                    (4..rest.len()).find(|&i| rest[i] == 7 || rest[i..].starts_with(b"\x1b\\"))
                else {
                    break;
                };
                out.extend_from_slice(&rest[..4]);
                out.extend_from_slice(b"fixture.local: ~\x07");
                offset += end + if rest[end] == 7 { 1 } else { 2 };
                continue;
            }
        }
        out.push(bytes[offset]);
        offset += 1;
    }
    bytes.drain(..offset);
    out
}

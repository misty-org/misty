// Exercise the real TUI and the same private launch contract as the Misty host.
// The disposable local server, its sockets, shells and config all belong to this test.
#![cfg(unix)]
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::{
    fs,
    io::{Read, Write},
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

const TUI: &str = env!("CARGO_BIN_EXE_misty-tui");
struct Session {
    dir: TempDir,
    env: Vec<(&'static str, String)>,
}

impl Session {
    fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("misty-tui-")
            .tempdir_in("/tmp")
            .unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut env = vec![
            ("HOME", root.display().to_string()),
            ("SHELL", "/bin/sh".to_owned()),
            ("PATH", "/usr/bin:/bin".to_owned()),
            ("TERM", "xterm-256color".to_owned()),
            ("TERM_PROGRAM", "Misty".to_owned()),
            ("HERDR_DISABLE_SOUND", "1".to_owned()),
            (
                "HERDR_CONFIG_PATH",
                root.join("config.toml").display().to_string(),
            ),
            (
                "HERDR_SOCKET_PATH",
                root.join("a.sock").display().to_string(),
            ),
            (
                "HERDR_SESSION",
                "misty-0123456789abcdef0123456789abcdef".to_owned(),
            ),
            (
                "HERDR_MANAGED_SESSION",
                "misty-0123456789abcdef0123456789abcdef".to_owned(),
            ),
            (
                "HERDR_MANAGED_SOCKET_PATH",
                root.join("a.sock").display().to_string(),
            ),
        ];
        for (key, name) in [
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_STATE_HOME", "state"),
            ("XDG_CACHE_HOME", "cache"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_RUNTIME_DIR", "run"),
        ] {
            let path = root.join(name);
            fs::create_dir(&path).unwrap();
            env.push((key, path.display().to_string()));
        }
        fs::write(root.join("config.toml"), "onboarding = false\n").unwrap();
        Self { dir, env }
    }
    fn command(&self, args: &[&str]) -> Output {
        Command::new(TUI)
            .args(args)
            .env_clear()
            .envs(self.env.iter().cloned())
            .current_dir(self.dir.path())
            .output()
            .unwrap()
    }
    fn list(&self, object: &str) -> Vec<serde_json::Value> {
        let output = self.command(&[object, "list"]);
        assert!(
            output.status.success(),
            "{object} list failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        json["result"][format!("{object}s")]
            .as_array()
            .unwrap_or_else(|| panic!("unexpected {object} response: {json}"))
            .clone()
    }
    fn attach(&self) -> Client {
        let pair = native_pty_system().openpty(size(120, 36)).unwrap();
        let mut cmd = CommandBuilder::new(TUI);
        cmd.env_clear();
        for (key, val) in &self.env {
            cmd.env(key, val);
        }
        cmd.cwd(self.dir.path());
        let child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut chunk = [0; 16384];
            while let Ok(n) = reader.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                if send.send(chunk[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let writer = pair.master.take_writer().unwrap();
        let mut client = Client {
            child,
            writer,
            master: pair.master,
            output: receive,
            startup: Vec::new(),
        };
        // A reconnect can already have a live socket during the terminal capabilities
        // probe. Wait for the client's first full frame before sending key presses.
        until(|| {
            assert!(
                client.child.try_wait().unwrap().is_none(),
                "TUI client exited before becoming ready"
            );
            client.startup.extend(client.output.try_iter().flatten());
            client.startup.len() > 1024
                && self.dir.path().join("a-client.sock").exists()
                && self.command(&["pane", "list"]).status.success()
        });
        client
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if self.dir.path().join("a.sock").exists() {
            let _ = self.command(&["server", "stop"]);
        }
    }
}
fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
    }
}
struct Client {
    child: Box<dyn Child + Send + Sync>,
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    output: std::sync::mpsc::Receiver<Vec<u8>>,
    startup: Vec<u8>,
}
impl Client {
    fn send(&mut self, bytes: &[u8]) {
        self.writer.write_all(bytes).unwrap();
        self.writer.flush().unwrap();
    }
    fn rename(&mut self, key: u8, name: &str) {
        self.prefix(key);
        // Clear any initial value in Herdr's native text editor.
        self.send(format!("\x15{name}\r").as_bytes());
    }
    fn prefix(&mut self, key: u8) {
        self.writer.write_all(&[2]).unwrap();
        self.writer.flush().unwrap();
        thread::sleep(Duration::from_millis(100));
        self.writer.write_all(&[key]).unwrap();
        self.writer.flush().unwrap();
    }
    fn detach(&mut self) {
        self.prefix(b'q');
        until(|| self.child.try_wait().unwrap().is_some_and(|s| s.success()));
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
#[track_caller]
fn until(mut condition: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(8);
    while !condition() {
        assert!(
            Instant::now() < end,
            "timed out waiting for isolated Misty TUI"
        );
        thread::sleep(Duration::from_millis(60));
    }
}
#[test]
fn desktop_keyboard_is_negotiated_only_for_the_managed_local_viewer() {
    let mut session = Session::new();
    for (version, paired, probes) in [
        (Some("kitty-v1"), false, false),
        (None, false, true),
        (Some("kitty-v1\x1b[c"), false, true),
        (Some("kitty-v1"), true, true),
    ] {
        let before = session.env.len();
        if let Some(value) = version {
            session.env.push(("MISTY_HERDR_KEYBOARD", value.into()));
        }
        if paired {
            session.env.push(("HERDR_MANAGED_PAIRED", "1".into()));
        }
        // Give the native client no device replies. The opted-in renderer
        // must get flags 7 without a query, even when it sees only a frame.
        let mut client = session.attach();
        let startup = String::from_utf8_lossy(&client.startup);
        assert!(startup.contains("\x1b[>7u"));
        assert_eq!(startup.contains("\x1b[?1016$p\x1b[?u\x1b[c"), probes);
        session.env.truncate(before);
        client.detach();
    }
}

#[test]
fn keyboard_split_detach_and_reconnect_in_a_private_session() {
    let session = Session::new();
    let mut first = session.attach();
    first.master.resize(size(132, 40)).unwrap();
    let panes = || {
        session
            .list("pane")
            .into_iter()
            .map(|item| item["pane_id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    until(|| panes().len() == 1);
    first.prefix(b'v');
    until(|| panes().len() == 2);
    first.prefix(b'-');
    until(|| panes().len() == 3);
    // Managed panes share one edge. A nested split must join it rather than
    // painting a second frame. PTY chunks can break a UTF-8 glyph in half.
    let mut bytes = Vec::new();
    until(|| {
        bytes.extend(first.output.try_iter().flatten());
        let cells = String::from_utf8_lossy(&bytes);
        cells.contains('┬') && cells.contains('├')
    });
    let ids = panes();
    first.detach();
    assert_eq!(panes(), ids);
    let mut second = session.attach();
    assert_eq!(panes(), ids);
    second.detach();
    assert!(session.command(&["server", "stop"]).status.success());
}

#[test]
fn local_labels_focus_and_tabs_survive_reattach_and_private_server_restore() {
    let session = Session::new();
    let mut client = session.attach();
    client.rename(b'W', "ProjectOne");
    until(|| session.list("workspace")[0]["label"] == "ProjectOne");
    client.rename(b'T', "Checks");
    until(|| session.list("tab")[0]["label"] == "Checks");
    client.rename(b'P', "FirstPane");
    until(|| session.list("pane")[0]["label"] == "FirstPane");
    client.prefix(b'v');
    until(|| session.list("pane").len() == 2);
    client.rename(b'P', "SecondPane");
    let focused = |label: &str| {
        session
            .list("pane")
            .iter()
            .any(|p| p["focused"] == true && p["label"] == label)
    };
    until(|| focused("SecondPane"));
    client.prefix(b'h');
    until(|| focused("FirstPane"));
    client.prefix(b'\t');
    until(|| focused("SecondPane"));
    client.prefix(b'c');
    client.send(b"\r");
    until(|| session.list("tab").len() == 2);
    client.prefix(b'1');
    until(|| session.list("tab")[0]["focused"] == true && focused("SecondPane"));
    client.detach();
    let mut attached = session.attach();
    assert!(focused("SecondPane"));
    assert_eq!(session.list("tab")[0]["label"], "Checks");
    attached.detach();
    assert!(session.command(&["server", "stop"]).status.success());
    until(|| !session.dir.path().join("a.sock").exists());
    let mut restored = session.attach();
    let tabs = session.list("tab");
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs[0]["label"], "Checks");
    assert_eq!(tabs[0]["pane_count"], 2);
    assert_eq!(session.list("workspace")[0]["label"], "ProjectOne");
    assert!(focused("SecondPane"));
    restored.prefix(b'h');
    until(|| focused("FirstPane"));
    restored.detach();
}

#[test]
#[cfg(target_os = "macos")]
fn local_copy_yields_osc52_when_native_copy_is_unavailable() {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use std::os::unix::fs::PermissionsExt;
    let mut session = Session::new();
    // Only our disposable pbcopy can be resolved. Never use the real pasteboard.
    let home = session.dir.path().canonicalize().unwrap();
    let stub = home.join("pbcopy");
    fs::write(
        &stub,
        "#!/bin/sh\n/bin/cat > \"$HOME/test-selection\"\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o700)).unwrap();
    session
        .env
        .iter_mut()
        .find(|(key, _)| *key == "PATH")
        .unwrap()
        .1 = home.display().to_string();
    let mut client = session.attach();
    let mut output = Vec::new();
    client.send(b"printf 'MISTY_%s\\n' COPY\r");
    until(|| {
        output.extend(client.output.try_iter().flatten());
        String::from_utf8_lossy(&output).contains("MISTY_COPY")
    });
    client.prefix(b'[');
    client.send(b"k0Vy");
    let mut data = Vec::new();
    until(|| {
        data.extend(client.output.try_iter().flatten());
        String::from_utf8_lossy(&data).contains("\x1b]52;c;")
    });
    let bytes = fs::read(home.join("test-selection")).unwrap();
    assert_eq!(String::from_utf8_lossy(&bytes).trim(), "MISTY_COPY");
    let frame = format!("\x1b]52;c;{}\x07", STANDARD.encode(bytes));
    until(|| {
        data.extend(client.output.try_iter().flatten());
        String::from_utf8_lossy(&data).contains(&frame)
    });
    client.detach();
}

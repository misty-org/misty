//! Exercises the real desktop transport, peer policy and worker pair. No GUI,
//! launch agent, user configuration or existing host is needed.
//! Build the worker pair with `buildAgentsProgram(["dev"])`, then run
//! `cargo test -p agents --test terminal_recovery -- --ignored` in src-tauri.
#![cfg(target_os = "macos")]
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use protocol::{
    ClientKind, ClientMessage as Msg, HostClient, HostError, Reply, SessionPaths, TuiOwner,
};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SESSION: &str = "a-123456789abc0001";
const CHANNEL: &str = "dev-test";
const OLD: &str = "tui-a9ee15af-fb2b-4da2-bfbb-b5494cc52428";
const NEW: &str = "tui-fc384777-a100-4026-a4ea-2b0bd4abcebd";

#[test]
#[ignore = "requires the installed misty-tui beside the macOS host and a PTY"]
fn a_private_herdr_shell_survives_the_loss_of_its_desktop_host() {
    let exe = std::env::current_exe().unwrap();
    if let Some(path) = std::env::var_os("MISTY_RECOVERY_TEST") {
        let root = PathBuf::from(path);
        assert_eq!(exe, root.join("recovery-test"));
        assert_eq!(std::env::current_dir().unwrap(), root);
        assert_eq!(protocol::paths::misty_root().unwrap(), root.join(".misty"));
        assert_eq!(std::env::var_os("HOME").unwrap(), root);
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(recover(&root));
        return;
    }

    // PeerPolicy requires the client and both workers in the same directory.
    // Never overwrite a binary in Cargo's deps directory to make that happen.
    let tmp = tempfile::Builder::new()
        .prefix("mtr-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let host = Path::new(env!("CARGO_BIN_EXE_misty-agents"));
    let tui = host.with_file_name("misty-tui");
    assert!(
        std::fs::symlink_metadata(&tui).is_ok_and(|f| f.is_file() && f.len() > 0),
        "stage the desktop misty-tui beside {}",
        host.display()
    );
    std::fs::copy(host, root.join("misty-agents")).unwrap();
    std::fs::copy(tui, root.join("misty-tui")).unwrap();
    std::fs::copy(exe, root.join("recovery-test")).unwrap();
    let result = Command::new(root.join("recovery-test"))
        .env_clear()
        .env("HOME", &root)
        .env("MISTY_DATA_ROOT", &root)
        .env("MISTY_RECOVERY_TEST", &root)
        .env("TMPDIR", &root)
        .env("SHELL", "/bin/sh")
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "en_US.UTF-8")
        .current_dir(&root)
        .stdin(Stdio::null())
        .args([
            "--ignored",
            "--nocapture",
            "--exact",
            "a_private_herdr_shell_survives_the_loss_of_its_desktop_host",
        ])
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
                account: "fixture".into(),
                profile: "test".into(),
                window_id: "fixture-window".into(),
                space: Some("space-one".into()),
            },
            window: "fixture-window".into(),
            folder: PathBuf::new(),
            engine_folders: vec![],
            env: vec![
                ("SHELL".into(), "/bin/sh".into()),
                ("PATH".into(), "/usr/bin:/bin".into()),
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
    client
        .request(Msg::TerminalAttach {
            id: id.into(),
            since_seq: None,
        })
        .await
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let screen = client
            .request(Msg::TerminalRead {
                id: id.into(),
                lines: 40,
            })
            .await
            .unwrap();
        if matches!(screen, Reply::TerminalText { text, .. } if text.trim().len() > 8) {
            return;
        }
        assert!(Instant::now() < deadline, "Herdr never drew the terminal");
        tokio::time::sleep(Duration::from_millis(70)).await;
    }
}

async fn marker(client: &HostClient, id: &str, file: &str) -> String {
    let init = if id == OLD { "token=original; " } else { "" };
    let command = format!("{init}printf '%s:%s\\n' \"$$\" \"$token\" > {file}\r");
    client
        .request(Msg::TerminalWrite {
            id: id.into(),
            bytes: command.into_bytes(),
        })
        .await
        .unwrap();
    let scratch = std::fs::read_dir(".misty/terminal-scratch")
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        if let Ok(value) = std::fs::read_to_string(scratch.join(file)) {
            if value.ends_with('\n') {
                return value;
            }
        }
        assert!(Instant::now() < deadline, "no private shell marker: {file}");
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}

async fn recover(root: &Path) {
    let (host, client) = start(root).await;
    open(&client, OLD).await;
    let before = marker(&client, OLD, "before").await;
    assert!(before.ends_with(":original\n"));
    drop(host);
    drop(client);

    let (_replacement, client) = start(root).await;
    assert!(matches!(
        client
            .request(Msg::TerminalAttach {
                id: OLD.into(),
                since_seq: None
            })
            .await,
        Err(HostError::NotFound(_))
    ));
    open(&client, NEW).await;
    assert_eq!(
        marker(&client, NEW, "after").await,
        before,
        "lost the original shell PID or variable"
    );
    client
        .request(Msg::TerminalClose { id: NEW.into() })
        .await
        .unwrap();
}

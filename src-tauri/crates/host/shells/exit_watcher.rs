use std::process::Stdio;

use tokio::process::{Child, Command};

const WATCH_SCRIPT: &str = r#"read -r _line; kill -9 -- "-$1""#;

pub struct ExitWatcher {
    _child: Child,
}

impl ExitWatcher {
    pub fn start(group: i32) -> std::io::Result<Self> {
        Command::new("/bin/sh")
            .args(["-c", WATCH_SCRIPT, "exit-watcher"])
            .arg(group.to_string())
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map(|child| Self { _child: child })
    }

    pub async fn stop(mut self) {
        let _ = self._child.kill().await;
    }
}

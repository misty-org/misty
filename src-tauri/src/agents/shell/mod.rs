mod workspace;

#[cfg(desktop)]
pub mod commands;

use std::{path::Path, path::PathBuf, sync::Arc, time::Duration};

use protocol::{ClientMessage, HostError, Reply};
use serde::Serialize;
use tokio::sync::watch;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_TIMEOUT: Duration = Duration::from_secs(600);
const ANSWER_GRACE: Duration = Duration::from_secs(30);
const SHARED_FOLDER_LINK: &str = "shared-folder";

pub struct SharedFolder {
    pub root: PathBuf,
    pub writable: bool,
}

pub struct ShellRequest {
    pub workspace_key: String,
    pub command: String,
    pub timeout: Option<Duration>,
    pub folder: Option<SharedFolder>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShellOutcome {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_folder: Option<&'static str>,
}

fn shell_error(error: HostError) -> String {
    match error {
        HostError::Failed(code) if code.starts_with("shell_") => code,
        other => {
            eprintln!("an agent's command couldn't reach Misty's agents host: {other}");
            "shell_unavailable".into()
        }
    }
}

pub async fn forget_workspace(misty_dir: &Path, key: &str) -> Result<(), String> {
    let folder = workspace::folder(misty_dir, key);
    if let Ok(hub) = crate::host::current() {
        hub.request(ClientMessage::ShellForget {
            workspace: folder.clone(),
        })
        .await
        .map_err(shell_error)?;
    }
    let misty_dir = misty_dir.to_path_buf();
    let key = key.to_owned();
    tokio::task::spawn_blocking(move || workspace::forget(&misty_dir, &key))
        .await
        .map_err(|error| error.to_string())?
}

pub async fn run(
    misty_dir: &Path,
    request: ShellRequest,
    stop: Arc<watch::Sender<bool>>,
) -> Result<ShellOutcome, String> {
    if request.command.trim().is_empty() {
        return Err("shell_command_empty".into());
    }
    if request.workspace_key.trim().is_empty() {
        return Err("shell_workspace_missing".into());
    }
    let hub = crate::host::current().map_err(|_| "shell_unavailable".to_owned())?;
    let client = hub.client().await.map_err(shell_error)?;
    let timeout = request.timeout.unwrap_or(DEFAULT_TIMEOUT).min(MAX_TIMEOUT);
    let job = uuid::Uuid::new_v4().to_string();
    let asked = client.request_within(
        ClientMessage::ShellRun {
            job: job.clone(),
            workspace: workspace::folder(misty_dir, &request.workspace_key),
            command: request.command,
            timeout_ms: timeout.as_millis() as u64,
            folder: request.folder.map(|folder| (folder.root, folder.writable)),
        },
        timeout + ANSWER_GRACE,
    );
    tokio::pin!(asked);
    let mut stopped = stop.subscribe();
    let stopping = async move {
        let _ = stopped.wait_for(|stop| *stop).await;
    };
    let answer = tokio::select! {
        answer = &mut asked => answer,
        () = stopping => {
            let _ = client.request(ClientMessage::ShellCancel { job }).await;
            asked.await
        }
    };
    match answer.map_err(shell_error)? {
        Reply::Shell(result) => Ok(ShellOutcome {
            exit_code: result.exit_code,
            stdout: result.stdout,
            stderr: result.stderr,
            timed_out: result.timed_out,
            truncated: result.truncated,
            shared_folder: result.shared_folder.map(|_| SHARED_FOLDER_LINK),
        }),
        other => {
            eprintln!("Misty's agents host answered a command with {other:?}");
            Err("shell_unavailable".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bad_requests_are_refused_before_reaching_the_host() {
        let stop = Arc::new(watch::Sender::new(false));
        let empty = run(
            Path::new("/tmp/misty"),
            ShellRequest {
                workspace_key: "chat".into(),
                command: "  ".into(),
                timeout: None,
                folder: None,
            },
            stop.clone(),
        );
        assert_eq!(empty.await.unwrap_err(), "shell_command_empty");
        let keyless = run(
            Path::new("/tmp/misty"),
            ShellRequest {
                workspace_key: " ".into(),
                command: "true".into(),
                timeout: None,
                folder: None,
            },
            stop,
        );
        assert_eq!(keyless.await.unwrap_err(), "shell_workspace_missing");
    }

    #[test]
    fn a_chat_has_its_own_workspace_folder() {
        let misty = Path::new("/Users/me/.misty/dev/default");
        let folder = workspace::folder(misty, "acct\nchat");
        assert_eq!(
            folder.parent(),
            Some(misty.join("agent-workspaces").as_path())
        );
        assert_ne!(folder, workspace::folder(misty, "acct\nother"));
        assert_eq!(folder.file_name().unwrap().len(), 64);
    }
}

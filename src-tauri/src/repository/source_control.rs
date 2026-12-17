// Read-only equivalent of T3 Code's SourceControlSettings provider check.
// No user-supplied command, path, host or credential crosses this boundary.
use super::forge::augmented_cli_path;
use serde::Serialize;
use std::{future::Future, path::PathBuf, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Status {
    Missing,
    Available,
    Verified,
    Unverified,
    TimedOut,
}

#[derive(Serialize)]
pub(crate) struct ToolStatus {
    git: Status,
    github: Status,
    gitlab: Status,
}

fn executable(program: &str) -> Option<PathBuf> {
    let name = format!("{program}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&augmented_cli_path())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&name))
        .find(|path| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                path.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            path.is_file()
        })
}

async fn execute(program: &'static str, args: &'static [&'static str]) -> Status {
    let Some(path) = executable(program) else {
        return Status::Missing;
    };
    // Never pipe or retain auth status output, even on failure. Run outside
    // any checkout, with prompting, update checks and inherited hosts disabled.
    let result = Command::new(&path)
        .current_dir(path.parent().unwrap())
        .args(args)
        .env("PATH", augmented_cli_path())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1")
        .env("GLAB_CHECK_UPDATE", "false")
        .env_remove("GH_HOST")
        .env_remove("GITLAB_HOST")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status()
        .await;
    if result.is_ok_and(|status| status.success()) {
        Status::Available
    } else {
        Status::Unverified
    }
}

async fn probe<F: Future<Output = Status>>(
    run: impl Fn(&'static str, &'static [&'static str]) -> F,
    program: &'static str,
    auth: Option<&'static [&'static str]>,
) -> Status {
    let version = timeout(Duration::from_secs(2), run(program, &["--version"]))
        .await
        .unwrap_or(Status::TimedOut);
    let Some(args) = auth.filter(|_| version == Status::Available) else {
        return version;
    };
    match timeout(Duration::from_secs(6), run(program, args)).await {
        Ok(Status::Available) => Status::Verified,
        Ok(_) => Status::Unverified, // May be offline, signed out, or expired.
        Err(_) => Status::TimedOut,
    }
}

async fn check<F: Future<Output = Status>>(
    run: impl Fn(&'static str, &'static [&'static str]) -> F + Copy,
) -> ToolStatus {
    let (git, github, gitlab) = tokio::join!(
        probe(run, "git", None),
        probe(
            run,
            "gh",
            Some(&["auth", "status", "--hostname", "github.com"])
        ),
        probe(
            run,
            "glab",
            Some(&["auth", "status", "--hostname", "gitlab.com"])
        )
    );
    ToolStatus {
        git,
        github,
        gitlab,
    }
}

#[tauri::command]
pub async fn repo_source_control_status(webview: tauri::Webview) -> Result<ToolStatus, String> {
    crate::project::person_window(&webview)?;
    Ok(check(execute).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_checks_fixed_hosts_for_installed_tools() {
        let status = check(|program, args| async move {
            match (program, args) {
                ("git" | "gh", ["--version"]) => Status::Available,
                ("gh", ["auth", "status", "--hostname", "github.com"]) => Status::Available,
                ("glab", ["--version"]) => Status::Missing,
                _ => panic!("unexpected invocation"),
            }
        })
        .await;
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            serde_json::json!({"git":"available","github":"verified","gitlab":"missing"})
        );
    }

    #[tokio::test(start_paused = true)]
    async fn limits_wait_and_does_not_assume_a_failed_check_means_signed_out() {
        let status = check(|program, args| async move {
            match (program, args) {
                ("git", ["--version"]) | ("gh", ["auth", "status", "--hostname", "github.com"]) => {
                    std::future::pending().await
                }
                ("gh" | "glab", ["--version"]) => Status::Available,
                ("glab", ["auth", "status", "--hostname", "gitlab.com"]) => Status::Unverified,
                _ => panic!("unexpected invocation"),
            }
        })
        .await;
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            serde_json::json!({"git":"timed-out","github":"timed-out","gitlab":"unverified"})
        );
    }
}

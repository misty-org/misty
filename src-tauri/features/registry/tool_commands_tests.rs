#![cfg(unix)]

use std::path::PathBuf;
use std::sync::Mutex;

use super::*;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-tool-commands-")
        .tempdir()
        .unwrap()
}

fn program(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn fake_git(dir: &Path, reaches: &str) -> PathBuf {
    let log = dir.join("git.log");
    program(
        dir,
        "git",
        &format!(
            "echo \"$* $GIT_TERMINAL_PROMPT\" >> '{}'\n\
             case \"$1\" in\n\
             --version) echo 'git version 2.47.0' ;;\n\
             ls-remote) [ \"$4\" = 'https://github.com/{reaches}' ] || exit 128 ;;\n\
             esac",
            log.display()
        ),
    )
}

fn fake_gh(dir: &Path, signed_in: bool) -> PathBuf {
    let status = if signed_in { 0 } else { 1 };
    program(
        dir,
        "gh",
        &format!(
            "case \"$1 $2\" in\n\
             '--version ') echo 'gh version 2.60.0' ;;\n\
             'auth status') exit {status} ;;\n\
             esac"
        ),
    )
}

#[tokio::test]
async fn git_status_asks_each_tool_in_turn() {
    let dir = scratch();
    let git = fake_git(dir.path(), "cli/cli");
    let gh = fake_gh(dir.path(), true);
    let status = git_status_with(Some(git.clone()), Some(gh), " cli/cli.git ")
        .await
        .unwrap();
    assert!(status.git && status.reaches_repo && status.gh && status.gh_signed_in);
    assert_eq!(
        status.git_path.as_deref(),
        Some(git.to_string_lossy().as_ref())
    );
    let log = std::fs::read_to_string(dir.path().join("git.log")).unwrap();
    assert_eq!(
        log,
        "--version 0\nls-remote --quiet -- https://github.com/cli/cli HEAD 0\n"
    );
}

#[tokio::test]
async fn a_repository_git_cant_reach_and_a_signed_out_gh_say_so() {
    let dir = scratch();
    let git = fake_git(dir.path(), "cli/cli");
    let gh = fake_gh(dir.path(), false);
    let status = git_status_with(Some(git), Some(gh), "someone/private")
        .await
        .unwrap();
    assert!(status.git && !status.reaches_repo);
    assert!(status.gh && !status.gh_signed_in);
}

#[tokio::test]
async fn missing_or_broken_tools_are_reported_absent() {
    let dir = scratch();
    let broken = program(dir.path(), "broken", "exit 1");
    let status = git_status_with(Some(broken.clone()), None, "cli/cli")
        .await
        .unwrap();
    assert!(!status.git && status.git_path.is_none() && !status.reaches_repo);
    assert!(!status.gh && !status.gh_signed_in);
    let status = git_status_with(None, Some(broken), "cli/cli")
        .await
        .unwrap();
    assert!(!status.git && !status.gh);
}

#[tokio::test]
async fn only_an_owner_and_a_name_are_checked() {
    let refused = git_status_with(None, None, "-c/core.sshCommand").await;
    assert_eq!(
        refused.err().as_deref(),
        Some("That isn't a GitHub repository's owner/name.")
    );
}

fn fake_gh_login(dir: &Path, login: &str, setup: u8) -> PathBuf {
    program(
        dir,
        "gh",
        &format!(
            "if [ \"$1 $2\" = 'auth login' ]; then\n{login}\nfi\n\
             if [ \"$1 $2\" = 'auth setup-git' ]; then exit {setup}; fi"
        ),
    )
}

async fn signing_in(gh: &Path) -> (Result<(), String>, Vec<serde_json::Value>, Vec<String>) {
    let emitted = Mutex::new(Vec::new());
    let opened = Mutex::new(Vec::new());
    let result = sign_in_with(
        gh,
        &|payload| emitted.lock().unwrap().push(payload),
        |url| opened.lock().unwrap().push(url),
    )
    .await;
    (
        result,
        emitted.into_inner().unwrap(),
        opened.into_inner().unwrap(),
    )
}

#[tokio::test]
async fn sign_in_shows_the_code_and_opens_githubs_page_once() {
    let dir = scratch();
    let gh = fake_gh_login(
        dir.path(),
        "printf '\\033[0;33m!\\033[0m First copy your one-time code: AB12-CD34\\n' >&2\n\
         sleep 0.1\n\
         echo 'Open this URL to continue in your web browser: https://github.com/login/device'\n\
         echo 'https://github.com/login/device again'\n\
         echo 'Logged in as misty'",
        0,
    );
    let (result, emitted, opened) = signing_in(&gh).await;
    assert_eq!(result, Ok(()));
    assert_eq!(opened, vec!["https://github.com/login/device".to_string()]);
    assert_eq!(
        emitted,
        vec![
            json!({ "phase": "code", "code": "AB12-CD34" }),
            json!({ "phase": "browser", "url": "https://github.com/login/device", "code": "AB12-CD34" }),
        ]
    );
}

#[tokio::test]
async fn a_sign_in_that_fails_says_ghs_last_words() {
    let dir = scratch();
    let gh = fake_gh_login(
        dir.path(),
        "echo 'error: access denied' >&2\necho\nexit 1",
        0,
    );
    let (result, _, opened) = signing_in(&gh).await;
    assert_eq!(result, Err("error: access denied".to_string()));
    assert!(opened.is_empty());

    let quiet = fake_gh_login(dir.path(), "exit 1", 0);
    let (result, _, _) = signing_in(&quiet).await;
    assert_eq!(result, Err("GitHub sign-in didn't finish.".to_string()));
}

#[tokio::test]
async fn a_sign_in_git_cant_use_is_reported() {
    let dir = scratch();
    let gh = fake_gh_login(dir.path(), "echo done", 1);
    let (result, _, _) = signing_in(&gh).await;
    assert_eq!(
        result,
        Err("Signed in, but git couldn't be set up to use it.".to_string())
    );
    let missing = dir.path().join("no-gh");
    let (result, _, _) = signing_in(&missing).await;
    assert_eq!(result, Err("The GitHub CLI couldn't start.".to_string()));
}

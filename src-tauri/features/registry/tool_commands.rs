use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Webview};
use tokio::io::{AsyncBufReadExt, BufReader};

use super::tools;

pub const INSTALL_EVENT: &str = "misty://tools-install";
pub const CHANGED_EVENT: &str = "misty://tools-changed";
pub const GH_SIGN_IN_EVENT: &str = "misty://gh-sign-in";

const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const REACH_TIMEOUT: Duration = Duration::from_secs(25);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(16 * 60);

fn require_person(webview: &Webview) -> Result<(), String> {
    crate::browser::app_windows::is_person_window(webview.label())
        .then_some(())
        .ok_or_else(|| "Only Misty's own windows can manage tools.".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolView {
    id: String,
    name: String,
    maker: String,
    source: String,
    license: String,
    description: String,
    installed: bool,
    version: Option<String>,
    latest: String,
    update: bool,
    installing: bool,
    size: u64,
    path: Option<String>,
    found_elsewhere: Option<String>,
}

#[tauri::command]
pub fn tools_list(webview: Webview) -> Result<Vec<ToolView>, String> {
    require_person(&webview)?;
    let installing = tools::installing();
    Ok(tools::catalog()
        .into_iter()
        .map(|entry| {
            let held = tools::installed(&entry.id);
            let path = tools::tool_path(&entry.id);
            let installed = path.is_some();
            ToolView {
                update: installed && !tools::up_to_date(&entry),
                installing: installing.contains(&entry.id),
                version: held.filter(|_| installed).map(|held| held.version),
                path: path.map(|path| path.to_string_lossy().into_owned()),
                found_elsewhere: tools::found_elsewhere(&entry.id)
                    .map(|path| path.to_string_lossy().into_owned()),
                size: entry.build().map_or(0, |build| build.size),
                latest: entry.version,
                installed,
                id: entry.id,
                name: entry.name,
                maker: entry.maker,
                source: entry.source,
                license: entry.license,
                description: entry.description,
            }
        })
        .collect())
}

#[tauri::command]
pub async fn tool_install(app: AppHandle, webview: Webview, id: String) -> Result<String, String> {
    require_person(&webview)?;
    let entry = tools::entry(&id).ok_or_else(|| "Misty doesn't know that tool.".to_string())?;
    if tools::up_to_date(&entry) {
        if let Some(path) = tools::tool_path(&id) {
            return Ok(path.to_string_lossy().into_owned());
        }
    }
    if !tools::begin(&id) {
        return Err(format!("{} is already on its way.", entry.name));
    }
    let owner = webview.label().to_string();
    let progress = |received: u64, total: u64| {
        let _ = app.emit_to(
            owner.as_str(),
            INSTALL_EVENT,
            json!({ "id": id, "received": received, "total": total }),
        );
    };
    let unpacking = || {
        let _ = app.emit_to(
            owner.as_str(),
            INSTALL_EVENT,
            json!({ "id": id, "phase": "unpacking" }),
        );
    };
    let result = tools::install(&entry, &progress, &unpacking).await;
    tools::end(&id);
    let payload = match &result {
        Ok(_) => json!({ "id": id, "phase": "done" }),
        Err(error) => json!({ "id": id, "phase": "failed", "error": error }),
    };
    let _ = app.emit_to(owner.as_str(), INSTALL_EVENT, payload);
    let _ = app.emit(CHANGED_EVENT, ());
    result.map(|path| path.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn tool_remove(app: AppHandle, webview: Webview, id: String) -> Result<(), String> {
    require_person(&webview)?;
    if tools::installing().contains(&id) {
        return Err("Wait until the download ends.".into());
    }
    tools::remove(&id)?;
    let _ = app.emit(CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub fn tool_path(webview: Webview, id: String) -> Result<Option<String>, String> {
    require_person(&webview)?;
    Ok(tools::tool_path(&id).map(|path| path.to_string_lossy().into_owned()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    git: bool,
    git_path: Option<String>,
    reaches_repo: bool,
    gh: bool,
    gh_signed_in: bool,
}

fn valid_repo(repo: &str) -> bool {
    static REPO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})/[A-Za-z0-9_.-]{1,100}$").expect("pattern")
    });
    REPO.is_match(repo) && !repo.ends_with("/.") && !repo.ends_with("/..")
}

fn quiet_command(program: &Path) -> tokio::process::Command {
    let mut command = crate::engines::resolve::command_for(program);
    command
        .env("PATH", tools::search_path())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
    crate::engines::turn::own_group(&mut command);
    #[cfg(windows)]
    crate::engines::hide_console(&mut command);
    command
}

async fn succeeds(program: &Path, arguments: &[&str], limit: Duration) -> bool {
    let mut command = quiet_command(program);
    command.args(arguments);
    matches!(
        tokio::time::timeout(limit, command.output()).await,
        Ok(Ok(output)) if output.status.success()
    )
}

#[tauri::command]
pub async fn git_status(webview: Webview, repo: String) -> Result<GitStatus, String> {
    require_person(&webview)?;
    git_status_with(tools::git_program(), tools::gh_program(), &repo).await
}

async fn git_status_with(
    git_path: Option<std::path::PathBuf>,
    gh_path: Option<std::path::PathBuf>,
    repo: &str,
) -> Result<GitStatus, String> {
    let repo = repo.trim().trim_end_matches(".git").to_string();
    if !valid_repo(&repo) {
        return Err("That isn't a GitHub repository's owner/name.".into());
    }
    let git = match &git_path {
        Some(program) => succeeds(program, &["--version"], CHECK_TIMEOUT).await,
        None => false,
    };
    let url = format!("https://github.com/{repo}");
    let reaches_repo = match (&git_path, git) {
        (Some(program), true) => {
            succeeds(
                program,
                &["ls-remote", "--quiet", "--", &url, "HEAD"],
                REACH_TIMEOUT,
            )
            .await
        }
        _ => false,
    };
    let gh = match &gh_path {
        Some(program) => succeeds(program, &["--version"], CHECK_TIMEOUT).await,
        None => false,
    };
    let gh_signed_in = match (&gh_path, gh) {
        (Some(program), true) => {
            succeeds(
                program,
                &["auth", "status", "--hostname", "github.com"],
                CHECK_TIMEOUT,
            )
            .await
        }
        _ => false,
    };
    Ok(GitStatus {
        git,
        git_path: git_path
            .filter(|_| git)
            .map(|path| path.to_string_lossy().into_owned()),
        reaches_repo,
        gh,
        gh_signed_in,
    })
}

static SIGNING_IN: AtomicBool = AtomicBool::new(false);

struct SignInHeld;

impl Drop for SignInHeld {
    fn drop(&mut self) {
        SIGNING_IN.store(false, Ordering::SeqCst);
    }
}

fn device_code(line: &str) -> Option<String> {
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"one-time code:\s*([A-Z0-9]{4}-[A-Z0-9]{4})").expect("pattern")
    });
    CODE.captures(line).map(|found| found[1].to_string())
}

fn device_url(line: &str) -> Option<String> {
    static URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(https://github\.com/login/device[A-Za-z0-9/?=&_-]*)").expect("pattern")
    });
    URL.captures(line).map(|found| found[1].to_string())
}

fn plain(line: &str) -> String {
    static ANSI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").expect("pattern"));
    ANSI.replace_all(line, "").into_owned()
}

#[tauri::command]
pub async fn git_install_system(webview: Webview) -> Result<(), String> {
    require_person(&webview)?;
    if !cfg!(target_os = "macos") {
        return Err("Get Git from Tools instead.".into());
    }
    let status = tokio::process::Command::new("/usr/bin/xcode-select")
        .arg("--install")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map_err(|error| format!("Misty couldn't start Apple's installer: {error}"))?;
    if status.success() || status.code() == Some(1) {
        Ok(())
    } else {
        Err("Apple's command line tools installer didn't open.".into())
    }
}

#[tauri::command]
pub async fn gh_sign_in(app: AppHandle, webview: Webview) -> Result<(), String> {
    require_person(&webview)?;
    if SIGNING_IN.swap(true, Ordering::SeqCst) {
        return Err("A GitHub sign-in is already open.".into());
    }
    let _held = SignInHeld;
    let owner = webview.label().to_string();
    let emit = |payload: serde_json::Value| {
        let _ = app.emit_to(owner.as_str(), GH_SIGN_IN_EVENT, payload);
    };
    let result = sign_in(&app, &emit).await;
    match &result {
        Ok(()) => emit(json!({ "phase": "done" })),
        Err(error) => emit(json!({ "phase": "failed", "error": error })),
    }
    result
}

async fn sign_in(app: &AppHandle, emit: &impl Fn(serde_json::Value)) -> Result<(), String> {
    let program = tools::gh_program().ok_or_else(|| "Get the GitHub CLI first.".to_string())?;
    sign_in_with(&program, emit, |url| {
        use tauri_plugin_opener::OpenerExt;
        let _ = app.opener().open_url(url, None::<&str>);
    })
    .await
}

async fn sign_in_with(
    program: &Path,
    emit: &impl Fn(serde_json::Value),
    open: impl Fn(String),
) -> Result<(), String> {
    let mut command = quiet_command(&program);
    command.args([
        "auth",
        "login",
        "--web",
        "--git-protocol",
        "https",
        "--hostname",
        "github.com",
    ]);
    let mut child = command
        .spawn()
        .map_err(|_| "The GitHub CLI couldn't start.".to_string())?;
    let (lines_tx, mut lines) = tokio::sync::mpsc::unbounded_channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        let tx = lines_tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx.send(line);
            }
        });
    }
    if let Some(stderr) = child.stderr.take() {
        let tx = lines_tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx.send(line);
            }
        });
    }
    drop(lines_tx);
    let mut code: Option<String> = None;
    let mut opened = false;
    let mut last = String::new();
    let watched = async {
        while let Some(line) = lines.recv().await {
            let line = plain(&line);
            if let Some(found) = device_code(&line) {
                code = Some(found.clone());
                emit(json!({ "phase": "code", "code": found }));
            }
            if let Some(url) = device_url(&line).filter(|_| !opened) {
                opened = true;
                emit(json!({ "phase": "browser", "url": url, "code": code }));
                open(url);
            }
            if !line.trim().is_empty() {
                last = line.trim().to_string();
            }
        }
        child.wait().await
    };
    let status = tokio::time::timeout(SIGN_IN_TIMEOUT, watched)
        .await
        .map_err(|_| "The GitHub sign-in timed out. Try again.".to_string())?
        .map_err(|_| "The GitHub CLI stopped.".to_string())?;
    if !status.success() {
        return Err(if last.is_empty() {
            "GitHub sign-in didn't finish.".into()
        } else {
            last
        });
    }
    if !succeeds(
        program,
        &["auth", "setup-git", "--hostname", "github.com"],
        CHECK_TIMEOUT,
    )
    .await
    {
        return Err("Signed in, but git couldn't be set up to use it.".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "tool_commands_tests.rs"]
mod tool_commands_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_owner_and_a_name_reach_git() {
        assert!(valid_repo("cli/cli"));
        assert!(valid_repo("misty-org/misty.sdk"));
        assert!(!valid_repo("-c/x"));
        assert!(!valid_repo("cli"));
        assert!(!valid_repo("cli/cli/extra"));
        assert!(!valid_repo("cli/.."));
        assert!(!valid_repo("cli/x y"));
    }

    #[test]
    fn the_device_code_and_page_are_read_from_gh() {
        let line = "! First copy your one-time code: AB12-CD34";
        assert_eq!(device_code(line).as_deref(), Some("AB12-CD34"));
        let line = "Open this URL to continue in your web browser: https://github.com/login/device";
        assert_eq!(
            device_url(line).as_deref(),
            Some("https://github.com/login/device")
        );
        assert_eq!(device_url("https://evil.example/login/device"), None);
        assert_eq!(plain("\u{1b}[0;33m!\u{1b}[0m code"), "! code");
    }
}

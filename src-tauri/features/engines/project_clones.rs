use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use database::store::Store;
use serde::Serialize;
use tauri::{State, Webview};

use super::commands::blocking;
use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;

const CLONE_TIME: Duration = Duration::from_secs(60 * 60);
const GIT_TIME: Duration = Duration::from_secs(10 * 60);
const WORKTREES: &str = "worktrees";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatProject {
    pub space_id: String,
    pub project_id: String,
    pub repo: String,
    pub key: String,
    pub name: String,
    pub task: String,
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn data_dir(db: &Store) -> Option<PathBuf> {
    db.path().parent()?.parent().map(Path::to_path_buf)
}

pub(crate) fn worktree_root(db: &Store) -> Option<PathBuf> {
    data_dir(db).map(|data| data.join(WORKTREES))
}

pub(crate) fn safe_id(id: &str) -> Result<&str, String> {
    let fine = !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    fine.then_some(id)
        .ok_or_else(|| "That isn't a Project Misty knows.".to_string())
}

pub(crate) fn repo_name(repo: &str) -> Result<(&str, &str), String> {
    let (owner, name) = repo
        .trim()
        .split_once('/')
        .ok_or("A Project's repository is written owner/name.")?;
    let part = |text: &str| {
        !text.is_empty()
            && text.len() <= 100
            && text != "."
            && text != ".."
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !part(owner) || !part(name) {
        return Err("A Project's repository is written owner/name.".into());
    }
    Ok((owner, name))
}

fn worktree_of(db: &Store, project: &str, conversation: &str) -> Result<PathBuf, String> {
    let root = worktree_root(db).ok_or("Misty couldn't find its data folder.")?;
    Ok(root
        .join(safe_id(project)?)
        .join(super::chat_folder::folder_name(conversation)?))
}

pub(crate) fn has_own_git(folder: &Path) -> bool {
    file_access::fs::exists(folder.join(".git"))
}

fn label(project: &ChatProject) -> String {
    if !project.name.trim().is_empty() {
        project.name.trim().to_owned()
    } else if !project.repo.is_empty() {
        project.repo.clone()
    } else {
        "this Project".to_owned()
    }
}

pub(crate) fn thread_folder(db: &Store, account: &str, conversation: &str) -> Option<PathBuf> {
    let project = chat_project(db, account, conversation)?;
    let worktree = worktree_of(db, &project.project_id, conversation).ok()?;
    if file_access::fs::is_dir(&worktree) {
        return Some(worktree);
    }
    if !project.repo.is_empty() {
        return None;
    }
    clone_path(db, account, &project.space_id, &project.project_id)
        .filter(|folder| file_access::fs::is_dir(folder) && !has_own_git(folder))
}

pub(crate) fn chat_project(db: &Store, account: &str, conversation: &str) -> Option<ChatProject> {
    db.connect()
        .ok()?
        .query_row(
            "SELECT space_id, project_id, repo, project_key, project_name, task_key FROM chat_projects
             WHERE account = ?1 AND conversation_id = ?2",
            [account, conversation],
            |row| {
                Ok(ChatProject {
                    space_id: row.get(0)?,
                    project_id: row.get(1)?,
                    repo: row.get(2)?,
                    key: row.get(3)?,
                    name: row.get(4)?,
                    task: row.get(5)?,
                })
            },
        )
        .ok()
}

pub(crate) fn set_chat_project(
    db: &Store,
    account: &str,
    conversation: &str,
    project: &ChatProject,
) -> Result<(), String> {
    db.connect()
        .map_err(text)?
        .execute(
            "INSERT INTO chat_projects (account, conversation_id, space_id, project_id, repo,
                 project_key, project_name, task_key, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (account, conversation_id) DO UPDATE SET space_id = ?3, project_id = ?4,
                 repo = ?5, project_key = ?6, project_name = ?7, task_key = ?8, updated_at = ?9",
            rusqlite::params![
                account,
                conversation,
                project.space_id,
                project.project_id,
                project.repo,
                project.key,
                project.name,
                project.task,
                now()
            ],
        )
        .map(|_| ())
        .map_err(text)
}

pub(crate) fn drop_chat_project(
    db: &Store,
    account: &str,
    conversation: &str,
) -> Result<(), String> {
    db.connect()
        .map_err(text)?
        .execute(
            "DELETE FROM chat_projects WHERE account = ?1 AND conversation_id = ?2",
            [account, conversation],
        )
        .map(|_| ())
        .map_err(text)
}

pub(crate) fn clone_path(db: &Store, account: &str, space: &str, project: &str) -> Option<PathBuf> {
    let path: String = db
        .connect()
        .ok()?
        .query_row(
            "SELECT path FROM project_clones
             WHERE account_id = ?1 AND space_id = ?2 AND project_id = ?3",
            [account, space, project],
            |row| row.get(0),
        )
        .ok()?;
    Some(PathBuf::from(path))
}

fn set_clone(
    db: &Store,
    account: &str,
    space: &str,
    project: &str,
    path: &str,
) -> Result<(), String> {
    db.connect()
        .map_err(text)?
        .execute(
            "INSERT INTO project_clones (account_id, space_id, project_id, path, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (account_id, space_id, project_id) DO UPDATE SET path = ?4, updated_at = ?5",
            rusqlite::params![account, space, project, path, now()],
        )
        .map(|_| ())
        .map_err(text)
}

pub(crate) fn all_clones(db: &Store) -> Vec<PathBuf> {
    let Ok(connection) = db.connect() else {
        return Vec::new();
    };
    let Ok(mut statement) = connection.prepare("SELECT DISTINCT path FROM project_clones") else {
        return Vec::new();
    };
    statement
        .query_map([], |row| row.get::<_, String>(0))
        .map(|rows| rows.flatten().map(PathBuf::from).collect())
        .unwrap_or_default()
}

fn git_program() -> Option<PathBuf> {
    crate::registry::tools::git_program()
}

fn search_path() -> std::ffi::OsString {
    let mut folders: Vec<PathBuf> = ["gh", "git"]
        .into_iter()
        .filter_map(crate::registry::tools::tool_path)
        .filter_map(|bin| bin.parent().map(Path::to_path_buf))
        .collect();
    folders.extend(std::env::split_paths(&super::resolve::search_path()));
    std::env::join_paths(folders).unwrap_or_else(|_| super::resolve::search_path())
}

async fn git(folder: &Path, arguments: &[&str], most: Duration) -> Result<String, String> {
    let program = git_program().ok_or("Git isn't installed on this computer.")?;
    let mut command = super::resolve::command_for(&program);
    command
        .args(arguments)
        .current_dir(folder)
        .env("PATH", search_path())
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    super::turn::own_group(&mut command);
    let output = tokio::time::timeout(most, command.output())
        .await
        .map_err(|_| "Git took too long.".to_string())?
        .map_err(|error| format!("Git could not be run: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn names_repo(remote: &str, repo: &str) -> bool {
    let remote = remote.trim().trim_end_matches('/');
    let remote = remote.strip_suffix(".git").unwrap_or(remote);
    let wanted = repo.to_ascii_lowercase();
    let lower = remote.to_ascii_lowercase();
    ["github.com/", "github.com:"]
        .iter()
        .any(|host| lower.ends_with(&format!("{host}{wanted}")))
}

async fn clone_of(folder: &Path, repo: &str) -> Result<(), String> {
    let top = git(folder, &["rev-parse", "--show-toplevel"], GIT_TIME)
        .await
        .map_err(|_| "That folder isn't a Git repository.".to_string())?;
    let top = file_access::fs::canonicalize(top.trim()).map_err(text)?;
    let folder = file_access::fs::canonicalize(folder).map_err(text)?;
    if top != folder {
        return Err("Pick the top folder of the clone.".into());
    }
    let remotes = git(&folder, &["remote", "-v"], GIT_TIME).await?;
    let found = remotes
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .any(|remote| names_repo(remote, repo));
    if found {
        Ok(())
    } else {
        Err(format!("That folder isn't a clone of {repo}."))
    }
}

pub(crate) async fn thread_worktree(
    db: &Store,
    account: &str,
    conversation: &str,
) -> Result<Option<PathBuf>, String> {
    let (lookup_db, lookup_account, lookup_conversation) =
        (db.clone(), account.to_owned(), conversation.to_owned());
    let found = blocking(move || {
        Ok(
            chat_project(&lookup_db, &lookup_account, &lookup_conversation).map(|project| {
                let clone = clone_path(
                    &lookup_db,
                    &lookup_account,
                    &project.space_id,
                    &project.project_id,
                );
                (project, clone)
            }),
        )
    })
    .await?;
    let Some((project, clone)) = found else {
        return Ok(None);
    };
    let clone = clone
        .filter(|clone| file_access::fs::is_dir(clone))
        .ok_or_else(|| {
            if project.repo.is_empty() {
                format!(
                    "Choose {}'s folder on this computer first.",
                    label(&project)
                )
            } else {
                format!("Choose where to keep the clone of {} first.", project.repo)
            }
        })?;
    if project.repo.is_empty() && !has_own_git(&clone) {
        file_access::allow_linked_folder(&clone);
        return Ok(Some(clone));
    }
    let path = worktree_of(db, &project.project_id, conversation)?;
    if file_access::fs::is_dir(&path) {
        file_access::allow_linked_folder(&path);
        return Ok(Some(path));
    }
    if let Some(parent) = path.parent() {
        file_access::fs::create_dir_all(parent).map_err(text)?;
    }
    let _ = git(&clone, &["fetch", "--quiet", "origin"], GIT_TIME).await;
    let base = match git(
        &clone,
        &["rev-parse", "--verify", "origin/HEAD^{commit}"],
        GIT_TIME,
    )
    .await
    {
        Ok(commit) => commit.trim().to_owned(),
        Err(_) => git(
            &clone,
            &["rev-parse", "--verify", "HEAD^{commit}"],
            GIT_TIME,
        )
        .await
        .map_err(|_| format!("{} has no commit to start from.", label(&project)))?
        .trim()
        .to_owned(),
    };
    let branch = format!("misty/{conversation}");
    let target = path.to_str().ok_or("That folder's path can't be used.")?;
    let exists = git(
        &clone,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
        GIT_TIME,
    )
    .await
    .is_ok();
    let added = if exists {
        git(&clone, &["worktree", "add", target, &branch], GIT_TIME).await
    } else {
        git(
            &clone,
            &["worktree", "add", "-b", &branch, target, &base],
            GIT_TIME,
        )
        .await
    };
    added.map_err(|error| format!("Misty couldn't make this thread's worktree: {error}"))?;
    file_access::allow_linked_folder(&path);
    Ok(Some(path))
}

pub(crate) async fn forget_thread(db: &Store, account: &str, conversation: &str) {
    let Some(project) = chat_project(db, account, conversation) else {
        return;
    };
    let Ok(path) = worktree_of(db, &project.project_id, conversation) else {
        return;
    };
    if !file_access::fs::is_dir(&path) {
        let _ = drop_chat_project(db, account, conversation);
        return;
    }
    if let Some(clone) = clone_path(db, account, &project.space_id, &project.project_id) {
        if let Some(target) = path.to_str() {
            let _ = git(&clone, &["worktree", "remove", target], GIT_TIME).await;
            let _ = git(&clone, &["worktree", "prune"], GIT_TIME).await;
        }
    }
    let _ = drop_chat_project(db, account, conversation);
}

fn window_account(webview: &Webview) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only a profile's window can do that.".into());
    }
    account_of_window(webview.label()).ok_or_else(|| "This window has no account.".into())
}

async fn project_repo(space_id: &str, project_id: &str) -> Result<String, String> {
    let server = crate::server_api::active()?;
    let path = format!("/spaces/{}/projects", crate::server_api::segment(space_id));
    let answer: serde_json::Value = server.json(reqwest::Method::GET, &path, None).await?;
    answer["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|project| project["id"].as_str() == Some(project_id))
        .and_then(|project| project["github_repo"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| "That Project isn't in this Space.".to_string())
}

#[tauri::command]
pub async fn project_clone_get(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    space_id: String,
    project_id: String,
) -> Result<Option<String>, String> {
    let account = window_account(&webview)?;
    safe_id(&project_id)?;
    let db = state.environment.store();
    let found = blocking(move || Ok(clone_path(&db, &account, &space_id, &project_id))).await?;
    Ok(found.and_then(|path| {
        file_access::allow_linked_folder(&path);
        file_access::fs::is_dir(&path).then(|| path.to_string_lossy().into_owned())
    }))
}

#[tauri::command]
pub async fn project_clone_set(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    space_id: String,
    project_id: String,
    path: String,
) -> Result<String, String> {
    let account = window_account(&webview)?;
    safe_id(&project_id)?;
    let repo = project_repo(&space_id, &project_id).await?;
    if !repo.is_empty() {
        repo_name(&repo)?;
    }
    let folder = PathBuf::from(path.trim());
    if !folder.is_absolute() {
        return Err("Pick a folder on this computer.".into());
    }
    let protected = [state.environment.misty_dir()];
    crate::agents::shared_folders::check_root(&folder, &protected, dirs::home_dir().as_deref())?;
    file_access::allow_linked_folder(&folder);
    let checked = if repo.is_empty() {
        if file_access::fs::is_dir(&folder) {
            Ok(())
        } else {
            Err("That folder isn't on this computer.".to_string())
        }
    } else {
        clone_of(&folder, &repo).await
    };
    let real = file_access::fs::canonicalize(&folder).map_err(text);
    let real = match (checked, real) {
        (Ok(()), Ok(real)) => real,
        (Err(error), _) | (_, Err(error)) => {
            file_access::revoke_linked_folder(&folder);
            return Err(error);
        }
    };
    file_access::allow_linked_folder(&real);
    let kept = real.to_string_lossy().into_owned();
    let db = state.environment.store();
    let saved = kept.clone();
    blocking(move || set_clone(&db, &account, &space_id, &project_id, &saved)).await?;
    Ok(kept)
}

#[tauri::command]
pub async fn project_clone(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    space_id: String,
    project_id: String,
    repo: String,
    parent_dir: String,
) -> Result<String, String> {
    let account = window_account(&webview)?;
    safe_id(&project_id)?;
    let (_, name) = repo_name(&repo)?;
    let repo = repo.trim().to_owned();
    let parent = PathBuf::from(parent_dir.trim());
    if !parent.is_absolute() {
        return Err("Pick where to keep the clone.".into());
    }
    let target = parent.join(name);
    let protected = [state.environment.misty_dir()];
    crate::agents::shared_folders::check_root(&target, &protected, dirs::home_dir().as_deref())?;
    file_access::allow_linked_folder(&target);
    let taken = file_access::fs::read_dir(&target)
        .map(|mut entries| entries.next().is_some())
        .unwrap_or(false);
    if taken {
        file_access::revoke_linked_folder(&target);
        return Err(format!(
            "{} already holds a folder named {name}. Pick another place, or pick that folder if it's already a clone.",
            parent.display()
        ));
    }
    file_access::fs::create_dir_all(&parent).map_err(text)?;
    let url = format!("https://github.com/{repo}.git");
    let target_text = target
        .to_str()
        .ok_or("That folder's path can't be used.")?
        .to_owned();
    if let Err(error) = git(
        &parent,
        &["clone", "--quiet", &url, &target_text],
        CLONE_TIME,
    )
    .await
    {
        file_access::revoke_linked_folder(&target);
        let detail = error.lines().last().unwrap_or("").trim().to_owned();
        return Err(if detail.is_empty() {
            format!("Misty couldn't clone {repo}.")
        } else {
            format!("Misty couldn't clone {repo}. Git said: {detail}")
        });
    }
    let real = file_access::fs::canonicalize(&target).map_err(text)?;
    file_access::allow_linked_folder(&real);
    let kept = real.to_string_lossy().into_owned();
    let db = state.environment.store();
    let saved = kept.clone();
    blocking(move || set_clone(&db, &account, &space_id, &project_id, &saved)).await?;
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remotes_name_their_repository() {
        for remote in [
            "https://github.com/misty-org/misty.git",
            "https://github.com/misty-org/misty",
            "git@github.com:misty-org/misty.git",
            "ssh://git@github.com/Misty-Org/misty",
        ] {
            assert!(names_repo(remote, "misty-org/misty"), "{remote}");
        }
        assert!(!names_repo(
            "https://github.com/other/misty.git",
            "misty-org/misty"
        ));
        assert!(!names_repo(
            "https://github.com/misty-org/misty-ui.git",
            "misty-org/misty"
        ));
    }

    #[test]
    fn only_plain_repositories_are_cloned() {
        assert!(repo_name("misty-org/misty").is_ok());
        for bad in ["misty", "a/../b", "../x", "a/b/c", "a b/c", "/x"] {
            assert!(repo_name(bad).is_err(), "{bad}");
        }
    }
}

#[cfg(all(test, unix))]
#[path = "project_clones_tests.rs"]
mod more_tests;

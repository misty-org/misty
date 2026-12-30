//! Moves a chat to another of its owner's computers or servers. Its branch goes there as commits, pushed to the
//! repository it came from. What isn't committed stays and is named. Only the owner starts this.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use misty_core::project::git::Repo;
use misty_core::project::git_address::remote_key;
use misty_core::project::git_client::git_remotes_list;
use serde_json::{json, Value};

use super::super::RemoteControl;
use super::{life, store, tell, work};
use crate::host::remote::ssh_projects::SshFolder;

const ANSWERS_WITHIN: Duration = Duration::from_secs(15);

/// The remote the chat's branch is pushed to, and what makes it the same repository elsewhere.
fn remote_of(checkout: &Path) -> Result<(String, String), String> {
    let remotes = git_remotes_list(checkout)?;
    remotes
        .iter()
        .find(|remote| remote.name == "origin")
        .or_else(|| remotes.first())
        .and_then(|remote| Some((remote.name.clone(), remote_key(&remote.push_url)?)))
        .ok_or_else(|| "This project isn't on a Git server, so its branch can't go along.".into())
}

/// Runs one request in a folder on a server.
async fn asks(
    control: &Arc<RemoteControl>,
    folder: &str,
    request: Value,
    within: Duration,
) -> Result<Value, String> {
    let (bridge, folder) = (Arc::clone(&control.project_bridge), folder.to_owned());
    let asked = tokio::task::spawn_blocking(move || {
        bridge
            .call(Path::new(&folder), &request.to_string())
            .map_err(|(_, why)| why)
    });
    let said = tokio::time::timeout(within, asked)
        .await
        .map_err(|_| "It doesn't answer.".to_owned())?
        .map_err(|error| error.to_string())??;
    serde_json::from_str(&said).map_err(|error| error.to_string())
}

/// The folders on each server that are open here, by the server's name.
fn servers(control: &RemoteControl) -> BTreeMap<String, Vec<String>> {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for open in control.project_bridge.open_folders() {
        if let Some(at) = SshFolder::parse(Path::new(&open.path)) {
            found.entry(at.server).or_default().push(open.path);
        }
    }
    found
}

/// The folder on a server that holds the same repository.
async fn same_project(
    control: &Arc<RemoteControl>,
    folders: &[String],
    key: &str,
) -> Result<String, String> {
    let mut trouble = None;
    for folder in folders {
        match asks(
            control,
            folder,
            json!({ "op": "gitRemotesList" }),
            ANSWERS_WITHIN,
        )
        .await
        {
            Ok(said) => {
                let same = said["data"].as_array().into_iter().flatten().any(|remote| {
                    remote["name"] == json!("origin")
                        && remote["fetchUrl"].as_str().and_then(remote_key).as_deref() == Some(key)
                });
                if same {
                    return Ok(folder.clone());
                }
            }
            Err(why) => trouble = Some(why),
        }
    }
    Err(trouble.unwrap_or_else(|| {
        "This project isn't open there. Open its folder on the server first.".to_owned()
    }))
}

pub(super) async fn targets(
    control: &Arc<RemoteControl>,
    conversation: &str,
) -> Result<Value, String> {
    let chat = life::here(control, conversation)?;
    let checkout = PathBuf::from(&chat.checkout);
    let remote = tokio::task::spawn_blocking(move || remote_of(&checkout))
        .await
        .map_err(|error| error.to_string())?;
    let mut targets = Vec::new();
    let own = control.own_device_id().to_ascii_lowercase();
    match control.realtime.get("/me/devices").await {
        Ok(said) => {
            for device in said["devices"].as_array().into_iter().flatten() {
                let id = device["id"].as_str().unwrap_or_default();
                let platform = device["platform"]
                    .as_str()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let phone = ["ios", "android", "ipad", "iphone"]
                    .iter()
                    .any(|name| platform.contains(name));
                let mine = device["confirmed_at"].is_string() && !device["revoked_at"].is_string();
                if id.is_empty() || id.eq_ignore_ascii_case(&own) || phone || !mine {
                    continue;
                }
                let why = match &remote {
                    Err(why) => why.clone(),
                    Ok(_) if device["host_online"] != json!(true) => {
                        "Misty isn't running there now.".to_owned()
                    }
                    Ok(_) => String::new(),
                };
                targets.push(json!({
                    "id": id, "name": device["name"].as_str().unwrap_or(id), "kind": "computer",
                    "ready": why.is_empty(), "why": why,
                }));
            }
        }
        Err(why) => tracing::warn!(?why, "the owner's computers couldn't be read"),
    }
    let looks = servers(control).into_iter().map(|(name, folders)| {
        let remote = remote.clone();
        async move {
            let why = match remote {
                Err(why) => why,
                Ok((_, key)) => same_project(control, &folders, &key)
                    .await
                    .err()
                    .unwrap_or_default(),
            };
            json!({
                "id": name, "name": name, "kind": "ssh", "ready": why.is_empty(), "why": why,
            })
        }
    });
    targets.extend(futures_util::future::join_all(looks).await);
    Ok(json!({ "targets": targets }))
}

struct Branch {
    name: String,
    head: String,
    uncommitted: Vec<String>,
}

/// Pushes the chat's own branch, never the main one and never by force.
fn push(checkout: &Path, remote: &str) -> Result<Branch, String> {
    let status = misty_core::project::git_ops::git_status(checkout)?;
    let repo = Repo::write(checkout)?;
    let name = repo
        .branch()
        .ok_or("This chat's folder isn't on a branch. Switch to one before moving it.")?;
    let head = repo.head().ok_or("This branch has no commit yet.")?;
    let main = repo.ask([
        "symbolic-ref",
        "--short",
        &format!("refs/remotes/{remote}/HEAD"),
    ]);
    let is_main = matches!(name.as_str(), "main" | "master")
        || main.and_then(|main| main.strip_prefix(&format!("{remote}/")).map(str::to_owned))
            == Some(name.clone());
    if is_main {
        return Err(
            "This chat works on the main branch. Give it a branch of its own before moving it."
                .into(),
        );
    }
    // Without the repository's hooks: they could have been changed in the chat's computer, and would run on this one.
    repo.run()
        .person_remote()
        .args(["push", "--no-verify", "--set-upstream", remote])
        .arg(format!("refs/heads/{name}:refs/heads/{name}"))
        .run()
        .map_err(|error| error.plain(Some(remote)))?;
    Ok(Branch {
        name,
        head,
        uncommitted: status.entries.into_iter().map(|entry| entry.path).collect(),
    })
}

/// Makes a worktree with the branch on the server, or finds the one that is there from an earlier move.
async fn prepare(
    control: &Arc<RemoteControl>,
    folder: &str,
    branch: &Branch,
) -> Result<String, String> {
    const LONG: Duration = Duration::from_secs(10 * 60);
    let name = &branch.name;
    asks(
        control,
        folder,
        json!({ "op": "gitFetchBranch", "branch": name }),
        LONG,
    )
    .await?;
    let top = SshFolder::parse(Path::new(folder)).ok_or("This server's folder can't be read.")?;
    let on_server = |path: &str| {
        // The server's part of the address stays as it is written.
        let begins = folder.len() - top.path.to_string_lossy().len();
        format!("{}{path}", &folder[..begins])
    };
    let worktrees = |said: Value| {
        said["data"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|one| one["branch"].as_str() == Some(name.as_str()))
            .map(|one| {
                let word = |field: &str| one[field].as_str().unwrap_or_default().to_owned();
                (word("path"), word("head"))
            })
    };
    let list = || json!({ "op": "gitWorktreeList" });
    let known = worktrees(asks(control, folder, list(), ANSWERS_WITHIN).await?);
    if let Some((path, head)) = known {
        if head == branch.head {
            return Ok(on_server(&path));
        }
        return Err(format!(
            "The branch {name} is open on that server at {path} with other commits. Bring it up to date there first."
        ));
    }
    let dir: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let made = asks(
        control,
        folder,
        json!({
            "op": "gitBranchCreate", "name": name,
            "startPoint": format!("refs/remotes/origin/{name}"), "checkout": false,
        }),
        LONG,
    )
    .await;
    // A branch with this name may be there already. What counts is where it stands, which is checked below.
    if let Err(why) = made {
        tracing::debug!(%why, "the branch wasn't made on the server");
    }
    asks(
        control,
        folder,
        json!({
            "op": "gitWorktreeAdd", "path": format!(".worktrees/{dir}"), "branch": name,
            "createBranch": false,
        }),
        LONG,
    )
    .await?;
    match worktrees(asks(control, folder, list(), ANSWERS_WITHIN).await?) {
        Some((path, head)) if head == branch.head => Ok(on_server(&path)),
        Some(_) => Err(format!(
            "The branch {name} has other commits on that server. Bring it up to date there first."
        )),
        None => Err("The chat's folder couldn't be made on that server.".into()),
    }
}

pub(super) async fn to(
    control: &Arc<RemoteControl>,
    conversation: &str,
    target: &str,
) -> Result<Value, String> {
    let _one = control.build.machines.choosing.lock().await;
    let chat = life::here(control, conversation)?;
    let working = control
        .engines
        .of_conversation(conversation)
        .iter()
        .any(|session| session.open_turn.is_some());
    if working {
        return Err("This chat's agent is working. Wait until it is done, or stop it.".into());
    }
    let all = targets(control, conversation).await?;
    let picked = all["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|one| one["id"].as_str() == Some(target))
        .cloned()
        .ok_or("This computer isn't there any more.")?;
    if picked["ready"] != json!(true) {
        return Err(picked["why"].as_str().unwrap_or_default().to_owned());
    }
    let name = picked["name"].as_str().unwrap_or(target).to_owned();
    // Everything the computer holds comes back first, so that what stays behind is all there is.
    life::save_files(control, conversation).await?;
    let checkout = PathBuf::from(&chat.checkout);
    let (branch, key) = tokio::task::spawn_blocking(move || {
        let (remote, key) = remote_of(&checkout)?;
        push(&checkout, &remote).map(|branch| (branch, key))
    })
    .await
    .map_err(|error| error.to_string())??;
    let to_server = picked["kind"] == json!("ssh");
    let goes_to = if to_server {
        let folders = servers(control).remove(target).unwrap_or_default();
        let folder = same_project(control, &folders, &key).await?;
        prepare(control, &folder, &branch).await?
    } else {
        target.to_owned()
    };
    let known = control.build.machines.chat(conversation);
    let others = store::repositories(control, conversation)?
        .into_iter()
        .filter(|one| !one.main);
    let mut left: Vec<String> = branch
        .uncommitted
        .iter()
        .map(|path| format!("Not committed: {path}"))
        .collect();
    left.extend(store::kept(control, conversation)?.unwrap_or(chat).left_out);
    left.extend(
        work::commands_running(&known)
            .into_iter()
            .map(|command| format!("Was running: {command}")),
    );
    left.extend(others.map(|one| format!("The repository {}", one.folder)));
    left.push(
        "Programs, databases and other files outside the project on this chat's computer".into(),
    );
    if to_server {
        left.push(
            "The computer of its own. On the server its commands run on the server itself".into(),
        );
    }
    life::turn_off(control, conversation, "The chat moved.").await?;
    if let Err(why) = life::sleep(control, conversation).await {
        tracing::warn!(%why, "the computer of a chat that moved didn't go to sleep");
    }
    store::change(control, conversation, |chat| chat.moved_to = name)?;
    for session in control.engines.of_conversation(conversation) {
        let _ = control.engines.close(&session.session).await;
    }
    store::let_go(control, conversation)?;
    super::super::sharing::machine_left(control, conversation);
    tell(control, conversation);
    Ok(json!({ "target": goes_to, "left_behind": left, "branch": branch.name }))
}

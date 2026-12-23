//! What a files tool call is going to touch, worked out before any of it is done, so that every
//! folder it needs is asked for first and one no stops the whole call.
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use ::files::Access;
use serde_json::Value;

use super::{for_folder, AWAY};
use crate::agents::shared_folders::check_root;
use crate::files::{
    agent_authorize::{self as authorize, inside, shown, AgentCaller, Entry},
    agent_paths::checked,
    agent_reach::{Reach, Standing},
};

/// Folders one call may ask about. Someone who has to answer more stops reading the questions.
const FOLDERS_MOST: usize = 5;
/// How long one call waits for all its answers. An engine gives up on a tool after five minutes
/// (`MISTY_TOOL_TIMEOUT_MS`), and a question must not stay open after that.
const CALL_WAIT: Duration = Duration::from_secs(270);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Want {
    pub(crate) path: PathBuf,
    pub(crate) access: Access,
    /// The call takes a folder with everything in it.
    pub(crate) whole: bool,
}

fn text(input: &Value, key: &str) -> Option<PathBuf> {
    let text = input[key].as_str()?.trim();
    (!text.is_empty()).then(|| PathBuf::from(text))
}

fn texts(input: &Value, key: &str) -> Vec<PathBuf> {
    input[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|path| path.as_str().map(str::trim))
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// The paths a call names, and those it makes beside them. A call that doesn't say them says so
/// itself when it runs, and touches nothing.
fn wants(name: &str, input: &Value) -> Vec<Want> {
    let want = |path: PathBuf, access: Access, whole: bool| Want {
        path,
        access,
        whole,
    };
    let path = text(input, "path");
    let beside = |path: &Path, name: &str| path.parent().map(|folder| folder.join(name));
    let all = |access: Access, whole: bool| {
        texts(input, "paths")
            .into_iter()
            .map(move |path| want(path, access, whole))
    };
    let to = text(input, "to").map(|to| want(to, Access::Write, false));
    match name {
        "files.search" | "files.search_content" => text(input, "folder")
            .map(|folder| want(folder, Access::Read, false))
            .into_iter()
            .collect(),
        "files.write" | "files.restore" | "files.create_folder" => path
            .map(|path| want(path, Access::Write, false))
            .into_iter()
            .collect(),
        "files.rename" => {
            let renamed = path
                .as_deref()
                .zip(input["name"].as_str())
                .filter(|(_, name)| !name.contains(['/', '\\', '\0']))
                .and_then(|(path, name)| beside(path, name.trim()));
            path.map(|path| want(path, Access::Write, true))
                .into_iter()
                .chain(renamed.map(|path| want(path, Access::Write, false)))
                .collect()
        }
        "files.move" => all(Access::Write, true).chain(to).collect(),
        "files.copy" => all(Access::Read, true).chain(to).collect(),
        "files.trash" | "files.delete" => all(Access::Write, true).collect(),
        "files.tag" => all(Access::Write, false).collect(),
        "files.zip" => {
            let made = texts(input, "paths")
                .first()
                .and_then(|first| beside(first, "Archive.zip"))
                .map(|made| want(made, Access::Write, false));
            all(Access::Read, true).chain(to.or(made)).collect()
        }
        "files.extract" => {
            let made = path
                .as_deref()
                .and_then(|archive| beside(archive, "Archive"))
                .map(|made| want(made, Access::Write, false));
            path.map(|path| want(path, Access::Read, false))
                .into_iter()
                .chain(to.or(made))
                .collect()
        }
        _ => path
            .map(|path| want(path, Access::Read, false))
            .into_iter()
            .collect(),
    }
}

/// The folder a path is about: itself when it is one, or else the nearest one it is in.
fn folder_of(real: &Path) -> Result<PathBuf, String> {
    for place in real.ancestors() {
        match ::files::disk::agent_finds_folder(place) {
            Ok(Some(true)) => return Ok(place.to_path_buf()),
            Ok(_) => {}
            Err(error) => return Err(crate::files::failed(place, error)),
        }
    }
    Err("That path has no folder.".into())
}

/// Refuses the places an agent is never given, however the person would answer.
pub(crate) fn may_be_asked(folder: &Path) -> Result<(), String> {
    let never = |why: &str| {
        Err(format!(
            "Agents are never given {}, so the person wasn't asked. {why} Nothing was done.",
            shown(folder)
        ))
    };
    if let Err(error) = ::files::disk::check_agent(folder, Access::Read) {
        return never(&error.to_string());
    }
    if ::files::disk::is_drive_root(folder) {
        return never("Name a folder, not a whole disk.");
    }
    let real = |path: PathBuf| ::files::resolve_real_path(&path).unwrap_or(path);
    let misty: Vec<PathBuf> = ::files::paths::misty_root_dir()
        .map(real)
        .into_iter()
        .collect();
    let home = dirs::home_dir().map(real);
    match check_root(folder, &misty, home.as_deref()) {
        Ok(()) => Ok(()),
        Err(why) => never(&why),
    }
}

/// The folders to ask about, fewest first: one that holds another stands for both, and a yes to
/// changing a folder also lets the agent read it.
fn fewest(mut needed: Vec<(PathBuf, Access)>) -> Vec<(PathBuf, Access)> {
    needed.sort_by_key(|(folder, access)| (folder.components().count(), *access == Access::Read));
    let mut kept: Vec<(PathBuf, Access)> = Vec::new();
    for (folder, access) in needed {
        let covered = kept.iter().any(|(held, held_access)| {
            inside(&folder, held) && (access == Access::Read || *held_access == Access::Write)
        });
        if !covered {
            kept.push((folder, access));
        }
    }
    // A folder to change that holds one to read was found after it when both are as deep.
    let all = kept.clone();
    kept.retain(|(folder, access)| {
        *access == Access::Write
            || !all
                .iter()
                .any(|(held, held_access)| *held_access == Access::Write && inside(folder, held))
    });
    kept
}

fn needed(reach: &Reach, wants: &[Want]) -> Result<Vec<(PathBuf, Access)>, (PathBuf, String)> {
    let mut folders = Vec::new();
    for want in wants {
        let refused = |error: String| (want.path.clone(), error);
        let path = checked(&want.path, want.access).map_err(refused)?;
        let real = authorize::resolve(&path).map_err(refused)?;
        authorize::instructions_stay(&path, &real, want.access).map_err(refused)?;
        if want.whole {
            if let Some(folder) = reach.closed_within(&real, want.access).map_err(refused)? {
                return Err(refused(authorize::holds_closed_text(&folder, want.access)));
            }
        }
        match reach.standing(&real, want.access) {
            Standing::Open { .. } => {}
            Standing::Closed { folder, .. } => {
                return Err(refused(authorize::closed_text(&folder, want.access)))
            }
            Standing::Outside => {
                let folder = folder_of(&real).map_err(refused)?;
                may_be_asked(&folder).map_err(refused)?;
                folders.push((folder, want.access));
            }
        }
    }
    let folders = fewest(folders);
    if folders.len() > FOLDERS_MOST {
        return Err((
            folders[0].0.clone(),
            format!(
                "That is {} folders the person hasn't answered for, too many to ask about at \
once. Work on at most {FOLDERS_MOST} in one call. Nothing was done.",
                folders.len()
            ),
        ));
    }
    Ok(folders)
}

fn refused(caller: &AgentCaller, path: &Path, reason: String) -> String {
    let noted = authorize::record(
        caller,
        &Entry {
            grant: None,
            op: &caller.op,
            path,
            result: "denied",
            reason: Some(&reason),
            content_hash: None,
            replaced: None,
            bytes: None,
        },
    );
    match noted {
        Ok(()) => reason,
        Err(error) => error,
    }
}

/// Checks every path of a call and asks for each folder it needs, before any of it is done.
pub(crate) async fn ready(caller: &AgentCaller, name: &str, input: &Value) -> Result<(), String> {
    ready_for(caller, wants(name, input)).await
}

/// `ready` for the paths on this computer of a call that also reaches another one.
pub(crate) async fn ready_for(caller: &AgentCaller, wants: Vec<Want>) -> Result<(), String> {
    if wants.is_empty() {
        return Ok(());
    }
    let asked_by = caller.clone();
    let folders = crate::files::blocking(move || {
        let reach = authorize::reach(&asked_by)?;
        authorize::looking_for(&asked_by, || needed(&reach, &wants))
            .map_err(|(path, reason)| refused(&asked_by, &path, reason))
    })
    .await?;
    let ends = tokio::time::Instant::now() + CALL_WAIT;
    for (folder, access) in folders {
        let asked = tokio::time::timeout_at(ends, for_folder(caller, None, &folder, access));
        if let Err(reason) = asked.await.unwrap_or_else(|_| Err(AWAY.into())) {
            let caller = caller.clone();
            return crate::files::blocking(move || Err(refused(&caller, &folder, reason))).await;
        }
    }
    Ok(())
}

/// Where a path really is, once a run may use it for more than a files tool: anything in the folder
/// it works in, and what `ready_for` lets through. What the person closed stays closed in both.
pub(crate) async fn ready_in_run(
    caller: &AgentCaller,
    folder: &Path,
    path: &Path,
    access: Access,
) -> Result<PathBuf, String> {
    let (by, own, asked) = (caller.clone(), folder.to_path_buf(), path.to_path_buf());
    let known = crate::files::blocking(move || {
        in_own_folder(&by, &own, &asked, access).map_err(|reason| refused(&by, &asked, reason))
    })
    .await?;
    if let Some(real) = known {
        return Ok(real);
    }
    let want = Want {
        path: path.to_path_buf(),
        access,
        whole: true,
    };
    ready_for(caller, vec![want]).await?;
    let (by, asked) = (caller.clone(), path.to_path_buf());
    crate::files::blocking(move || {
        authorize::within(by, || {
            let admitted = crate::files::agent_paths::admit_path(&asked, access)?;
            authorize::resolve(&admitted)
        })
    })
    .await
}

fn in_own_folder(
    caller: &AgentCaller,
    folder: &Path,
    path: &Path,
    access: Access,
) -> Result<Option<PathBuf>, String> {
    let (real, own) = (authorize::resolve(path)?, authorize::resolve(folder)?);
    if !inside(&real, &own) {
        return Ok(None);
    }
    let within = real.strip_prefix(&own).unwrap_or(&real);
    if ::files::secrets::closed_to_agents(within) {
        return Err("Agents can't open secrets or keys. Nothing was done.".into());
    }
    authorize::instructions_stay(path, &real, access)?;
    let reach = authorize::reach(caller)?;
    if let Standing::Closed { folder, .. } = reach.standing(&real, access) {
        return Err(authorize::closed_text(&folder, access));
    }
    if let Some(closed) = reach.closed_within(&real, access)? {
        return Err(authorize::holds_closed_text(&closed, access));
    }
    Ok(Some(real))
}

/// Checks a call's paths once more after it read them, so that a folder taken back meanwhile gives
/// nothing away.
pub(crate) fn still_allowed(caller: &AgentCaller, name: &str, input: &Value) -> Result<(), String> {
    for want in wants(name, input) {
        if want.access == Access::Read {
            let path = checked(&want.path, want.access)?;
            authorize::decide(caller, &path, want.access)
                .map_err(|reason| refused(caller, &path, reason))?;
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
#[path = "agent_ask_plan_tests.rs"]
mod tests;

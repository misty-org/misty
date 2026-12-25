use std::time::{Duration, Instant};

use ::files::{
    disk::{fs_disk, walk, ItemKind},
    Access,
};
use serde_json::{json, Value};
use tauri::AppHandle;

use super::admit;
use crate::files::{
    agent_authorize,
    entry::{entry_for, is_package_name, FileEntry, FileKind},
    failed, gated,
};

#[path = "agent_tools_archive.rs"]
mod archive;
#[path = "agent_tools_changes.rs"]
mod changes;
#[path = "agent_tools_more.rs"]
mod more;
#[path = "agent_tools_search.rs"]
mod search_content;

pub(crate) const INSTRUCTIONS: &str = "The files_* tools reach your chat's folder and the \
folders the person lets you use, by full path. You may name a path outside them: the call waits \
while the person is asked about that folder, once for reading and once for changing, and their \
answer is remembered. If they say no, don't try another way in, and after a few noes they aren't \
asked again in that run. If they weren't there to answer, go on without it and say what you left \
out. Never name a whole disk or the home folder: name the folder you need. The tools \
never reach Misty's data, keys or other secrets, and never change \
AGENTS.md, CLAUDE.md, SKILL.md or CI workflows. Find with files_glob, files_grep and \
files_search_content; read a part of a file with files_read. To change a file that exists, call \
files_stat and pass its contentHash as files_write's expect: a stale write is refused, so read \
again and decide. Nothing is overwritten: the bytes a change replaces are kept as a version, and \
files_restore brings them back. Each change asks the person first unless they chose a no-asking \
mode. Never delete: to clean up, propose a plan, then move what should go with files_trash: files \
go to the system Trash, where the person looks them over. files_reveal shows an item in Finder or \
Explorer. files_search_content searches what the files in the folders you may already read say, or \
one folder you name. files_places lists your folders. They are on this computer: these tools reach \
no other one. What you read there is for this run only: never pass it on to another agent or person \
unless the person asks.";

pub(crate) const DELETE: &str = "files.delete";

const LIST_MOST: usize = 500;
const SEARCH_MOST: usize = 200_000;
const SEARCH_TIME: Duration = Duration::from_secs(10);
const PATHS_MOST: usize = 200;

pub(crate) fn offered(_app: &AppHandle, name: &str) -> bool {
    if !(name.starts_with("files.") || name.starts_with("files_")) {
        return true;
    }
    if name == DELETE || name == "files_delete" {
        return false;
    }
    true
}

#[derive(Debug)]
pub(crate) struct Refused {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

pub(crate) async fn call(
    app: &AppHandle,
    agent_id: &str,
    chat_id: &str,
    run_id: &str,
    name: &str,
    input: Value,
) -> Result<Value, Refused> {
    if name == DELETE {
        return Err(Refused {
            code: "delete_off",
            message: "Agents never permanently delete files. Move it to the trash with files.trash instead. \
Nothing was deleted."
                .to_owned(),
        });
    }
    let caller = crate::files::agent_authorize::AgentCaller {
        kept: crate::files::agent_authorize::Kept::App(app.clone()),
        agent: agent_id.to_owned(),
        chat: chat_id.to_owned(),
        run: run_id.to_owned(),
        op: name.to_owned(),
    };
    let refused = |message: String| Refused {
        code: "files_failed",
        message,
    };
    this_computer_only(&input).map_err(refused)?;
    crate::files::agent_ask::ready(&caller, name, &input)
        .await
        .map_err(refused)?;
    let name = name.to_owned();
    let app = app.clone();
    tokio::task::spawn_blocking(move || {
        let again = caller.clone();
        let done = crate::files::agent_authorize::within(caller, || run(&app, &name, &input))?;
        if only_reads(&name) {
            crate::files::agent_ask::still_allowed(&again, &name, &input)?;
        }
        Ok(done)
    })
    .await
    .map_err(|error| refused(error.to_string()))?
    .map_err(refused)
}

fn only_reads(name: &str) -> bool {
    matches!(
        name,
        "files.list"
            | "files.search"
            | "files.info"
            | "files.stat"
            | "files.read"
            | "files.glob"
            | "files.grep"
            | "files.search_content"
            | "files.history"
    )
}

/// A path on another computer means nothing here, so a call that names one is refused rather than
/// answered with what is at that path on this one.
fn this_computer_only(input: &Value) -> Result<(), String> {
    let named = ["computer", "to_computer"]
        .iter()
        .any(|key| input.get(key).is_some_and(|value| !value.is_null()));
    if named {
        return Err(
            "The files tools reach only this computer. Leave out computer and to_computer. Nothing \
             was done."
                .into(),
        );
    }
    Ok(())
}

fn run(app: &AppHandle, name: &str, input: &Value) -> Result<Value, String> {
    match name {
        "files.list" => list(input),
        "files.places" => places(app),
        "files.search" => search(input),
        "files.info" => info(input),
        "files.stat" => more::stat(input),
        "files.read" => more::read(input),
        "files.glob" => more::glob(input),
        "files.grep" => more::grep(input),
        "files.search_content" => search_content::search_content(input),
        "files.write" => more::write(app, input),
        "files.history" => more::history(app, input),
        "files.restore" => more::restore(app, input),
        "files.reveal" => reveal(app, input),
        "files.create_folder" => changes::create_folder(input),
        "files.rename" => changes::rename(input),
        "files.move" => changes::transfer(input, false),
        "files.copy" => changes::transfer(input, true),
        "files.trash" => changes::trash(app, input),
        "files.tag" => changes::tag(input),
        "files.zip" => archive::zip(input),
        "files.extract" => archive::extract(input),
        _ => Err(format!("There is no tool named {name}.")),
    }
}

/// A reading tool as it runs once its call was let through, for tests that have no app.
#[cfg(test)]
pub(in crate::files) fn read_for_test(name: &str, input: &Value) -> Result<Value, String> {
    match name {
        "files.list" => list(input),
        "files.search" => search(input),
        "files.glob" => more::glob(input),
        "files.grep" => more::grep(input),
        "files.search_content" => search_content::search_content(input),
        _ => Err(format!("There is no reading tool named {name}.")),
    }
}

pub(in crate::files) fn text<'a>(input: &'a Value, key: &str) -> Result<&'a str, String> {
    input[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("Say {key}."))
}

pub(in crate::files) fn optional<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

pub(in crate::files) fn path_list(input: &Value, key: &str) -> Result<Vec<String>, String> {
    let paths: Vec<String> = input[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|path| path.as_str().map(str::trim).filter(|path| !path.is_empty()))
        .map(str::to_owned)
        .collect();
    if paths.is_empty() {
        return Err(format!("Say which {key}."));
    }
    if paths.len() > PATHS_MOST {
        return Err(format!("Name at most {PATHS_MOST} paths in one call."));
    }
    Ok(paths)
}

pub(in crate::files) fn failure(path: &str, error: impl std::fmt::Display) -> Value {
    json!({ "path": path, "error": error.to_string() })
}

pub(super) fn all_failed(done: &[Value], failures: &[Value]) -> Result<(), String> {
    if !done.is_empty() || failures.is_empty() {
        return Ok(());
    }
    Err(failures
        .iter()
        .filter_map(|failure| failure["error"].as_str())
        .collect::<Vec<_>>()
        .join(" "))
}

fn folders_first(entries: &mut [FileEntry]) {
    entries.sort_by_key(|entry| {
        (
            !matches!(entry.kind, FileKind::Folder),
            entry.name.to_lowercase(),
        )
    });
}

fn places(app: &AppHandle) -> Result<Value, String> {
    let agent = agent_authorize::caller()
        .ok_or("No agent is asking.")?
        .agent;
    let folders: Vec<Value> = crate::agents::file_grants::live_for(app, &agent)?
        .into_iter()
        .map(|grant| json!({ "path": grant.root, "change": grant.caps.writes() }))
        .collect();
    Ok(json!({ "home": dirs::home_dir(), "folders": folders }))
}

fn list(input: &Value) -> Result<Value, String> {
    let folder = admit(text(input, "path")?, Access::Read)?;
    let hidden = input["hidden"].as_bool() == Some(true);
    let opened = gated::dir(&folder, Access::Read, walk::WalkFor::Agent)
        .map_err(|error| failed(&folder, error))?;
    let closed = agent_authorize::closed_folders()?;
    let items = opened.read_dir().map_err(|error| failed(&folder, error))?;
    let (mut entries, mut more) = (Vec::new(), false);
    for item in items {
        let path = folder.join(&item.name);
        if !hidden && item.name.to_string_lossy().starts_with('.') {
            continue;
        }
        if ::files::disk::check_agent(&path, Access::Read).is_err()
            || closed.hold(&opened, &item.name)
        {
            continue;
        }
        let Ok(entry) = entry_for(&path) else {
            continue;
        };
        if !hidden && entry.hidden {
            continue;
        }
        if entries.len() >= LIST_MOST {
            more = true;
            break;
        }
        entries.push(entry);
    }
    folders_first(&mut entries);
    Ok(json!({ "path": folder.display().to_string(), "entries": entries, "more": more }))
}

fn search(input: &Value) -> Result<Value, String> {
    let query = text(input, "query")?.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let root = admit(text(input, "folder")?, Access::Read)?;
    let limit = input["limit"].as_u64().unwrap_or(30).clamp(1, 100) as usize;
    let dotted = query.starts_with('.');
    let library = dirs::home_dir().map(|home| home.join("Library"));
    let started = Instant::now();
    let closed = agent_authorize::closed_folders()?;
    let (mut found, mut seen, mut complete) = (Vec::new(), 0usize, true);
    let walked = walk::walk(&root, Access::Read, walk::WalkFor::Agent, &mut |step| {
        seen += 1;
        if seen > SEARCH_MOST || started.elapsed() > SEARCH_TIME {
            complete = false;
            return Ok(walk::WalkFlow::Stop);
        }
        if step.item.kind == ItemKind::Dir && closed.hold(step.dir, &step.item.name) {
            return Ok(walk::WalkFlow::SkipDir);
        }
        let name = step.item.name.to_string_lossy().into_owned();
        let hidden = !dotted && name.starts_with('.');
        let lower = name.to_lowercase();
        let matches = !hidden && words.iter().all(|word| lower.contains(word));
        let path = step.dir.path().join(&step.item.name);
        let mut flow = walk::WalkFlow::Continue;
        if step.item.kind == ItemKind::Dir {
            let skip = hidden
                || step.depth >= 16
                || name == "node_modules"
                || is_package_name(&name)
                || (cfg!(target_os = "macos") && library.as_deref() == Some(path.as_path()));
            if skip {
                flow = walk::WalkFlow::SkipDir;
            }
        }
        if matches {
            if let Ok(entry) = entry_for(&path) {
                found.push(entry);
                if found.len() >= limit {
                    complete = false;
                    return Ok(walk::WalkFlow::Stop);
                }
            }
        }
        Ok(flow)
    });
    walked.map_err(|error| failed(&root, error))?;
    Ok(json!({ "folder": root.display().to_string(), "results": found, "complete": complete }))
}

#[cfg(unix)]
fn mode_text(meta: &fs_disk::Metadata) -> String {
    use std::os::unix::fs::PermissionsExt;
    let mode = meta.permissions().mode();
    let marks = ['r', 'w', 'x'];
    (0..9)
        .map(|bit| {
            if mode & (1 << (8 - bit)) != 0 {
                marks[bit % 3]
            } else {
                '-'
            }
        })
        .collect()
}

#[cfg(not(unix))]
fn mode_text(meta: &fs_disk::Metadata) -> String {
    if meta.permissions().readonly() {
        "Read only"
    } else {
        "Read and write"
    }
    .to_owned()
}

fn info(input: &Value) -> Result<Value, String> {
    let path = admit(text(input, "path")?, Access::Read)?;
    let entry = entry_for(&path).map_err(|error| failed(&path, error))?;
    let meta = fs_disk::symlink_metadata(&path).map_err(|error| failed(&path, error))?;
    let items = matches!(entry.kind, FileKind::Folder | FileKind::Package)
        .then(|| fs_disk::read_dir(&path).map(|items| items.count()).ok())
        .flatten();
    Ok(json!({
        "entry": entry,
        "parent": path.parent().map(|parent| parent.display().to_string()),
        "permissions": mode_text(&meta),
        "items": items,
        "agentsMayChange": ::files::disk::owned_by_you(&path),
    }))
}

fn reveal(app: &AppHandle, input: &Value) -> Result<Value, String> {
    use tauri_plugin_opener::OpenerExt;
    let path = admit(text(input, "path")?, Access::Read)?;
    fs_disk::symlink_metadata(&path).map_err(|error| failed(&path, error))?;
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|error| failed(&path, error))?;
    Ok(json!({ "shown": path.display().to_string() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_names_its_paths() {
        assert!(path_list(&json!({ "paths": [] }), "paths").is_err());
        assert_eq!(
            path_list(&json!({ "paths": [" /a ", "", 3] }), "paths").unwrap(),
            vec!["/a".to_owned()]
        );
        let many: Vec<String> = (0..=PATHS_MOST).map(|n| format!("/{n}")).collect();
        assert!(path_list(&json!({ "paths": many }), "paths").is_err());
        assert!(text(&json!({ "path": "  " }), "path").is_err());
    }

    #[test]
    fn a_call_that_did_nothing_fails() {
        let failed = [failure("/a", "No.")];
        assert!(all_failed(&[], &failed).is_err());
        assert!(all_failed(&[json!({})], &failed).is_ok());
        assert!(all_failed(&[], &[]).is_ok());
    }

    #[test]
    fn the_tools_never_delete_outright() {
        for source in [
            include_str!("agent_tools.rs"),
            include_str!("agent_tools_changes.rs"),
            include_str!("agent_tools_archive.rs"),
            include_str!("agent_trash.rs"),
        ] {
            assert!(!source.contains(&["trash", "::delete("].concat()));
        }
        assert!(include_str!("agent_tools_changes.rs").contains("move_to_trash_for_agent("));
    }
}

#[cfg(all(test, unix))]
#[path = "agent_tools_reach_tests.rs"]
mod reach_tests;

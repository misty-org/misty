use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::agents::run_control::tool_policy::RunFacts;
use crate::app::runtime::MistyRuntime;

pub(crate) const ARTIFACTS_SAVE: &str = "artifacts_save";
pub(crate) const ARTIFACTS_LIST: &str = "artifacts_list";
pub(crate) const ARTIFACTS_READ: &str = "artifacts_read";

pub(crate) const WIRE_NAMES: [&str; 3] = [ARTIFACTS_SAVE, ARTIFACTS_LIST, ARTIFACTS_READ];

pub(crate) const SAVE: &str = "artifacts.save";
pub(crate) const LIST: &str = "artifacts.list";
pub(crate) const READ: &str = "artifacts.read";

const MOST_READ: u64 = 4 * 1024 * 1024 * 1024;
const READ_FOLDER: &str = "artifacts";

const INSTRUCTIONS: &str =
    "What you make for the Project (images, video, audio, documents, designs, \
data, reports: anything but code) is saved as an artifact with artifacts_save, from a file in your \
folder. Saving the same file again makes a new version of it. artifacts_list lists the Project's \
artifacts and artifacts_read fetches one into your folder.";

struct Place {
    space: String,
    project: String,
    agent: String,
    thread: String,
    account: String,
    folder: Option<PathBuf>,
}

fn space_of(body: &Value) -> Option<String> {
    [&body["engine"]["space"], &body["agent_memory"]["space_id"]]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|space| !space.is_empty())
        .map(str::to_owned)
}

fn place_of(run_id: &str) -> Option<Place> {
    let body = crate::engines::runs::request_of(run_id)?;
    Some(Place {
        space: space_of(&body)?,
        project: body["agent_memory"]["project_id"].as_str().unwrap_or("").to_owned(),
        agent: body["agent_id"].as_str().unwrap_or("").to_owned(),
        thread: body["conversation_id"].as_str().unwrap_or("").to_owned(),
        account: body["account"].as_str().unwrap_or("").to_owned(),
        folder: crate::engines::runs::folder_of(run_id),
    })
}

pub(crate) fn instructions(run_id: &str) -> Option<&'static str> {
    place_of(run_id).map(|_| INSTRUCTIONS)
}

pub(crate) fn internal_name(run_id: &str, wire: &str) -> Option<&'static str> {
    let internal = match wire {
        ARTIFACTS_SAVE => SAVE,
        ARTIFACTS_LIST => LIST,
        ARTIFACTS_READ => READ,
        _ => return None,
    };
    place_of(run_id).map(|_| internal)
}

pub(crate) fn offered(run_id: &str) -> Vec<Value> {
    if place_of(run_id).is_none() {
        return Vec::new();
    }
    vec![
        json!({
            "name": ARTIFACTS_SAVE,
            "description": "Save a file from your folder as an artifact of this Project, sealed with its key, where every member finds it. Saving the same path again from this thread makes a new version of that artifact; earlier versions are kept.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "minLength": 1, "maxLength": 4096, "description": "The file, inside your folder: relative to it or absolute." },
                    "name": { "type": "string", "minLength": 1, "maxLength": 200, "description": "The artifact's name. The file's name when left out." },
                },
            },
        }),
        json!({
            "name": ARTIFACTS_LIST,
            "description": "List this Project's artifacts: their ids, names, kinds, sizes, versions and which agent and thread made them.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "mine": { "type": "boolean", "description": "Only what this agent made." },
                },
            },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": ARTIFACTS_READ,
            "description": "Fetch an artifact of this Project into your folder (under artifacts/) and answer where it landed. The newest version unless a version is given.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "minLength": 1, "maxLength": 128 },
                    "version": { "type": "integer", "minimum": 1 },
                },
            },
            "annotations": { "readOnlyHint": true },
        }),
    ]
}

fn refused(code: &str, message: impl Into<String>) -> (String, String) {
    (code.to_owned(), message.into())
}

fn server_refused(error: crate::server_api::ServerError) -> (String, String) {
    let code = if error.code.is_empty() {
        "artifacts_failed"
    } else {
        error.code.as_str()
    };
    refused(code, error.message)
}

fn inside(folder: &Path, asked: &str) -> Result<PathBuf, String> {
    let asked = Path::new(asked.trim());
    let joined = if asked.is_absolute() {
        asked.to_path_buf()
    } else {
        if asked
            .components()
            .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
        {
            return Err("Give a path inside your folder.".into());
        }
        folder.join(asked)
    };
    let root = file_access::fs::canonicalize(folder).map_err(|error| error.to_string())?;
    let real = file_access::fs::canonicalize(&joined)
        .map_err(|_| format!("There's no file at {}.", joined.display()))?;
    if !real.starts_with(&root) {
        return Err("Only files in your own folder can be saved as artifacts.".into());
    }
    if !file_access::fs::is_file(&real) {
        return Err(format!("{} isn't a file.", real.display()));
    }
    Ok(real)
}

fn relative(folder: &Path, file: &Path) -> String {
    let root = file_access::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    file.strip_prefix(&root)
        .unwrap_or(file)
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn shown(artifact: &super::Artifact) -> Value {
    json!({
        "id": artifact.id,
        "name": artifact.name,
        "mime": artifact.mime,
        "size": artifact.size,
        "version": artifact.current_version,
        "versions": artifact.version_count,
        "agent_id": artifact.agent_id,
        "thread_id": artifact.thread_id,
        "updated_at": artifact.updated_at,
    })
}

fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':') || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').trim().to_owned();
    if cleaned.is_empty() {
        "artifact".into()
    } else {
        cleaned.chars().take(200).collect()
    }
}

pub(crate) async fn call(
    app: &AppHandle,
    facts: &RunFacts,
    name: &str,
    input: Value,
) -> Result<Value, (String, String)> {
    let place = place_of(&facts.run_id).ok_or_else(|| {
        refused(
            "artifacts_unavailable",
            "This run belongs to no Space, so it has no artifacts.",
        )
    })?;
    let server = crate::server_api::active().map_err(|message| refused("signed_out", message))?;
    let keys = super::Keys::project();
    match name {
        SAVE => {
            let (artifact, before) =
                save(&server, &keys, &place, &input, || project_of(app, &place)).await?;
            if !place.thread.is_empty() {
                crate::engines::thread_turns::note_artifact(
                    app,
                    &place.thread,
                    &place.space,
                    &artifact.id,
                    before,
                    artifact.current_version,
                );
            }
            let mut answer = saved(&artifact, before);
            if let Some(pointer) = point_branch(app, &place, &artifact).await {
                answer["pointer"] = Value::String(pointer);
            }
            Ok(answer)
        }
        LIST => list(&server, &keys, &place, &input).await,
        READ => read(&server, &keys, &place, &input).await,
        _ => Err(refused(
            "unknown_tool",
            format!("There is no tool named {name}."),
        )),
    }
}

async fn list(
    server: &crate::server_api::Server,
    keys: &super::Keys,
    place: &Place,
    input: &Value,
) -> Result<Value, (String, String)> {
    let mine = input["mine"].as_bool() == Some(true);
    let filter = super::Filter {
        agent_id: mine.then_some(place.agent.as_str()),
        project_id: Some(place.project.as_str()).filter(|project| !project.is_empty()),
        ..Default::default()
    };
    let found = super::list(server, keys, &place.space, &filter)
        .await
        .map_err(server_refused)?;
    Ok(json!({ "artifacts": found.iter().map(shown).collect::<Vec<_>>() }))
}

async fn project_of(app: &AppHandle, place: &Place) -> String {
    if !place.project.is_empty() {
        return place.project.clone();
    }
    if place.thread.is_empty() {
        return String::new();
    }
    let db = app.state::<MistyRuntime>().environment.store();
    let (account, thread) = (place.account.clone(), place.thread.clone());
    tokio::task::spawn_blocking(move || {
        crate::project_repo::branches::chat_branch(&db, &account, &thread)
            .map(|branch| branch.project_id)
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default()
}

async fn point_branch(app: &AppHandle, place: &Place, artifact: &super::Artifact) -> Option<String> {
    if place.thread.is_empty() || artifact.current_version < 1 {
        return None;
    }
    let db = app.state::<MistyRuntime>().environment.store();
    let (account, thread) = (place.account.clone(), place.thread.clone());
    let name = artifact.name.clone();
    let pointer = crate::project_repo::review::Pointer {
        id: artifact.id.clone(),
        version: artifact.current_version,
    };
    let written = tokio::task::spawn_blocking(move || {
        crate::project_repo::review::point_chat_branch(&db, &account, &thread, &name, &pointer)
    })
    .await
    .ok()??;
    let path = written.ok()?;
    Some(match &place.folder {
        Some(folder) => relative(folder, &path),
        None => path.to_string_lossy().into_owned(),
    })
}

fn saved(artifact: &super::Artifact, before: u64) -> Value {
    json!({
        "ok": true,
        "artifact": shown(artifact),
        "new_version": before > 0,
    })
}

async fn save<F: std::future::Future<Output = String>>(
    server: &crate::server_api::Server,
    keys: &super::Keys,
    place: &Place,
    input: &Value,
    project: impl FnOnce() -> F,
) -> Result<(super::Artifact, u64), (String, String)> {
    let folder = place
        .folder
        .clone()
        .ok_or_else(|| refused("no_folder", "This run has no folder to save from."))?;
    let file = inside(&folder, input["path"].as_str().unwrap_or(""))
        .map_err(|message| refused("bad_path", message))?;
    let path = relative(&folder, &file);
    let name = input["name"]
        .as_str()
        .map(safe_name)
        .unwrap_or_else(|| safe_name(&file.file_name().unwrap_or_default().to_string_lossy()));
    let failed = |message: String| refused("artifacts_failed", message);
    let earlier = if place.thread.is_empty() {
        None
    } else {
        let filter = super::Filter {
            thread_id: Some(&place.thread),
            ..Default::default()
        };
        super::list(server, keys, &place.space, &filter)
            .await
            .map_err(server_refused)?
            .into_iter()
            .find(|artifact| artifact.path == path && artifact.thread_id == place.thread)
    };
    let source = super::Source::File(file.clone());
    match earlier {
        Some(earlier) => {
            let saved = super::add_version(
                server,
                keys,
                &place.space,
                &earlier.id,
                &source,
                &place.agent,
                &place.thread,
            )
            .await
            .map_err(failed)?;
            Ok((saved, earlier.current_version))
        }
        None => {
            let project = project().await;
            let tags = super::Tags {
                agent_id: &place.agent,
                thread_id: &place.thread,
                project_id: &project,
                path: &path,
            };
            let saved = super::create(server, keys, &place.space, &source, &name, "", &tags)
                .await
                .map_err(failed)?;
            Ok((saved, 0))
        }
    }
}

async fn read(
    server: &crate::server_api::Server,
    keys: &super::Keys,
    place: &Place,
    input: &Value,
) -> Result<Value, (String, String)> {
    let id = input["id"].as_str().unwrap_or("").trim();
    if id.is_empty() {
        return Err(refused("bad_input", "Say which artifact to read."));
    }
    let folder = place
        .folder
        .clone()
        .ok_or_else(|| refused("no_folder", "This run has no folder to fetch into."))?;
    let artifact = super::get(server, keys, &place.space, id)
        .await
        .map_err(server_refused)?;
    if !place.project.is_empty() && artifact.project_id != place.project {
        return Err(refused("not_found", "That artifact isn't in this agent's Project."));
    }
    let into = folder.join(READ_FOLDER);
    file_access::fs::create_dir_all(&into).map_err(|error| refused("io", error.to_string()))?;
    let to = into.join(safe_name(&artifact.name));
    let version = input["version"].as_u64().filter(|version| *version > 0);
    let size = super::download(server, keys, &place.space, id, version, &to, MOST_READ)
        .await
        .map_err(server_refused)?;
    Ok(json!({
        "path": to.to_string_lossy(),
        "size": size,
        "artifact": shown(&artifact),
        "version": version.unwrap_or(artifact.current_version),
    }))
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tools_tests;

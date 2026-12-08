use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use database::store::Store;

use crate::agents::run_control::tool_policy::RunFacts;
use crate::app::runtime::MistyRuntime;

pub(crate) const ARTIFACTS_SAVE: &str = "artifacts_save";
pub(crate) const ARTIFACTS_LIST: &str = "artifacts_list";
pub(crate) const ARTIFACTS_READ: &str = "artifacts_read";
pub(crate) const ARTIFACTS_OPEN: &str = "artifacts_open";

pub(crate) const WIRE_NAMES: [&str; 4] = [ARTIFACTS_SAVE, ARTIFACTS_LIST, ARTIFACTS_READ, ARTIFACTS_OPEN];

pub(crate) const SAVE: &str = "artifacts.save";
pub(crate) const LIST: &str = "artifacts.list";
pub(crate) const READ: &str = "artifacts.read";
pub(crate) const OPEN: &str = "artifacts.open";

const MOST_READ: u64 = 4 * 1024 * 1024 * 1024;
const READ_FOLDER: &str = "artifacts";

const INSTRUCTIONS: &str =
    "The Project's artifacts are its shared files, which every member sees. artifacts_save \
uploads a file from your outputs/ folder, only when the person asks or the Project's How we work memory \
says to; uploading the same output again makes a new version of its artifact, and an upload is refused \
when the artifact changed since you took it in. artifacts_list lists the Project's artifacts, \
artifacts_read fetches one into your folder to read, and artifacts_open brings one into outputs/ to work \
on, so its next upload is a new version of it.";

struct Place {
    space: String,
    project: String,
    agent: String,
    thread: String,
    chat: String,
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
    let thread = body["conversation_id"].as_str().unwrap_or("").to_owned();
    Some(Place {
        space: space_of(&body)?,
        project: body["agent_memory"]["project_id"].as_str().unwrap_or("").to_owned(),
        agent: body["agent_id"].as_str().unwrap_or("").to_owned(),
        chat: thread.clone(),
        thread,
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
        ARTIFACTS_OPEN => OPEN,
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
            "description": "Upload a file from your outputs/ folder to this Project's artifacts, sealed with its key, where every member finds it. Do this only when the person asks or the Project's How we work memory says to. Uploading the same output again makes a new version of its artifact; earlier versions are kept. The upload is refused if the artifact has a newer version than the one this output started from: take that in first with artifacts_open. Secrets, keys, installed dependencies, build output and system files never upload.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "minLength": 1, "maxLength": 4096, "description": "The file, inside outputs/: relative to outputs/ or your folder, or absolute." },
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
        json!({
            "name": ARTIFACTS_OPEN,
            "description": "Bring an artifact of this Project into your outputs/ folder to work on it, linked to that artifact, so its next upload with artifacts_save is a new version of it. The newest version unless a version is given. Answers where it landed.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "minLength": 1, "maxLength": 128 },
                    "version": { "type": "integer", "minimum": 1 },
                },
            },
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
            return Err("Give a path inside your outputs/ folder.".into());
        }
        folder.join(asked)
    };
    let root = file_access::fs::canonicalize(folder).map_err(|error| error.to_string())?;
    let real = file_access::fs::canonicalize(&joined)
        .map_err(|_| format!("There's no file at {}.", joined.display()))?;
    if !real.starts_with(&root) {
        return Err("Only files in your outputs/ folder can be uploaded to artifacts.".into());
    }
    if !file_access::fs::is_file(&real) {
        return Err(format!("{} isn't a file.", real.display()));
    }
    Ok(real)
}

fn in_outputs(asked: &str) -> &str {
    let asked = asked.trim();
    asked
        .strip_prefix("outputs/")
        .or_else(|| asked.strip_prefix("outputs\\"))
        .or_else(|| asked.strip_prefix("./outputs/"))
        .unwrap_or(asked)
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
    let mut place = place_of(&facts.run_id).ok_or_else(|| {
        refused(
            "artifacts_unavailable",
            "This run belongs to no Space, so it has no artifacts.",
        )
    })?;
    let server = crate::server_api::active().map_err(|message| refused("signed_out", message))?;
    let keys = super::Keys::project();
    let db = app.state::<MistyRuntime>().environment.store();
    if place.chat.is_empty() {
        if let Some(folder) = &place.folder {
            place.chat = crate::engines::chat_folder::chat_of_folder(&db, folder).unwrap_or_default();
        }
    }
    if place.project.is_empty() && !place.thread.is_empty() {
        let (store, account, thread) = (db.clone(), place.account.clone(), place.thread.clone());
        place.project = tokio::task::spawn_blocking(move || {
            crate::engines::chat_folder::project_of(&store, &account, &thread)
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    }
    match name {
        SAVE => {
            let (artifact, before) = save(&server, &keys, &db, &place, &input).await?;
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
            Ok(saved(&artifact, before))
        }
        LIST => list(&server, &keys, &place, &input).await,
        READ => read(&server, &keys, &place, &input).await,
        OPEN => open(&server, &keys, &db, &place, &input).await,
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

fn saved(artifact: &super::Artifact, before: u64) -> Value {
    json!({
        "ok": true,
        "artifact": shown(artifact),
        "new_version": before > 0,
    })
}

fn outputs_folder(place: &Place) -> Result<PathBuf, (String, String)> {
    let folder = place
        .folder
        .clone()
        .ok_or_else(|| refused("no_folder", "This run has no folder to work in."))?;
    let outputs = crate::engines::chat_folder::outputs_of(&folder);
    file_access::fs::create_dir_all(&outputs).map_err(|error| refused("io", error.to_string()))?;
    Ok(outputs)
}

async fn save(
    server: &crate::server_api::Server,
    keys: &super::Keys,
    db: &Store,
    place: &Place,
    input: &Value,
) -> Result<(super::Artifact, u64), (String, String)> {
    let outputs = outputs_folder(place)?;
    let file = inside(&outputs, in_outputs(input["path"].as_str().unwrap_or("")))
        .map_err(|message| refused("bad_path", message))?;
    let path = relative(&outputs, &file);
    if let Some(why) = super::guard::refused(&path) {
        return Err(refused(
            "never_uploaded",
            format!("outputs/{path} is {why}, which never goes to artifacts. Nothing was uploaded."),
        ));
    }
    let name = input["name"]
        .as_str()
        .map(safe_name)
        .unwrap_or_else(|| safe_name(&file.file_name().unwrap_or_default().to_string_lossy()));
    let failed = |message: String| refused("artifacts_failed", message);
    let source = super::Source::File(file.clone());
    let link = super::outputs::link_of(db, &place.account, &place.chat, &path);
    let earlier = match link {
        Some(link) => match super::get(server, keys, &link.space, &link.id).await {
            Ok(artifact) => Some((link, artifact)),
            Err(error) if error.status == 404 => {
                super::outputs::forget(db, &place.account, &place.chat, &path);
                None
            }
            Err(error) => return Err(server_refused(error)),
        },
        None => None,
    };
    let (saved, before, space) = match earlier {
        Some((link, artifact)) => {
            if artifact.current_version != link.version {
                return Err(refused(
                    "artifact_moved_on",
                    format!(
                        "{} has a newer version ({}) than the one outputs/{path} started from ({}). Nothing was uploaded. Take in the newer version first with artifacts_open (id {}), make your changes on it, then upload again.",
                        artifact.name, artifact.current_version, link.version, artifact.id
                    ),
                ));
            }
            let saved = super::add_version(
                server,
                keys,
                &link.space,
                &artifact.id,
                &source,
                &place.agent,
                &place.thread,
            )
            .await
            .map_err(failed)?;
            (saved, artifact.current_version, link.space)
        }
        None => {
            let tags = super::Tags {
                agent_id: &place.agent,
                thread_id: &place.thread,
                project_id: &place.project,
                path: &path,
            };
            let saved = super::create(server, keys, &place.space, &source, &name, "", &tags)
                .await
                .map_err(failed)?;
            (saved, 0, place.space.clone())
        }
    };
    let link = super::outputs::Link {
        space,
        id: saved.id.clone(),
        version: saved.current_version,
    };
    super::outputs::remember(db, &place.account, &place.chat, &path, &link)
        .map_err(|message| refused("io", message))?;
    Ok((saved, before))
}

fn plain_relative(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let fine = !path.as_os_str().is_empty()
        && path.components().all(|part| matches!(part, Component::Normal(_)));
    fine.then(|| path.to_path_buf())
}

fn free_name(outputs: &Path, name: &str) -> String {
    if !file_access::fs::exists(outputs.join(name)) {
        return name.to_owned();
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    (2..10_000)
        .map(|n| format!("{stem} ({n}){extension}"))
        .find(|candidate| !file_access::fs::exists(outputs.join(candidate)))
        .unwrap_or_else(|| format!("{stem} ({}){extension}", uuid::Uuid::new_v4().simple()))
}

async fn open(
    server: &crate::server_api::Server,
    keys: &super::Keys,
    db: &Store,
    place: &Place,
    input: &Value,
) -> Result<Value, (String, String)> {
    let id = input["id"].as_str().unwrap_or("").trim();
    if id.is_empty() {
        return Err(refused("bad_input", "Say which artifact to open."));
    }
    let outputs = outputs_folder(place)?;
    let artifact = super::get(server, keys, &place.space, id)
        .await
        .map_err(server_refused)?;
    if !place.project.is_empty() && artifact.project_id != place.project {
        return Err(refused("not_found", "That artifact isn't in this agent's Project."));
    }
    let path = super::outputs::path_of(db, &place.account, &place.chat, &artifact.id)
        .filter(|path| plain_relative(path).is_some())
        .unwrap_or_else(|| free_name(&outputs, &safe_name(&artifact.name)));
    let to = outputs.join(plain_relative(&path).ok_or_else(|| refused("bad_path", "That artifact can't land in outputs/."))?);
    if let Some(parent) = to.parent() {
        file_access::fs::create_dir_all(parent).map_err(|error| refused("io", error.to_string()))?;
    }
    let version = input["version"].as_u64().filter(|version| *version > 0);
    let size = super::download(server, keys, &place.space, &artifact.id, version, &to, MOST_READ)
        .await
        .map_err(server_refused)?;
    let version = version.unwrap_or(artifact.current_version);
    let link = super::outputs::Link {
        space: place.space.clone(),
        id: artifact.id.clone(),
        version,
    };
    super::outputs::remember(db, &place.account, &place.chat, &path, &link)
        .map_err(|message| refused("io", message))?;
    Ok(json!({
        "path": format!("outputs/{path}"),
        "size": size,
        "artifact": shown(&artifact),
        "version": version,
    }))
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

fn agent_of_chat(db: &Store, account: &str, conversation: &str) -> String {
    db.connect()
        .ok()
        .and_then(|connection| {
            connection
                .query_row(
                    "SELECT json_extract(document, '$.agentId') FROM agent_chats
                     WHERE account = ?1 AND kind = 'conversation' AND id = ?2",
                    rusqlite::params![account, conversation],
                    |row| row.get::<_, Option<String>>(0),
                )
                .ok()
                .flatten()
        })
        .unwrap_or_default()
}

#[tauri::command]
pub async fn chat_output_upload(
    webview: tauri::Webview,
    state: tauri::State<'_, MistyRuntime>,
    account: String,
    space_id: String,
    conversation: String,
    path: String,
) -> Result<Value, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own windows can do that.".into());
    }
    if space_id.trim().is_empty() {
        return Err("This chat belongs to no Space, so it has no artifacts.".into());
    }
    let db = state.environment.store();
    let (store, owner, chat) = (db.clone(), account.clone(), conversation.clone());
    let (folder, project, agent) = tokio::task::spawn_blocking(move || {
        (
            crate::engines::chat_folder::current(&store, &chat),
            crate::engines::chat_folder::project_of(&store, &owner, &chat).unwrap_or_default(),
            agent_of_chat(&store, &owner, &chat),
        )
    })
    .await
    .map_err(|error| error.to_string())?;
    let folder = folder.ok_or("This chat has no folder on this computer yet.")?;
    let place = Place {
        space: space_id,
        project,
        agent,
        thread: conversation.clone(),
        chat: conversation,
        account,
        folder: Some(folder),
    };
    let server = crate::server_api::active()?;
    let (artifact, before) = save(&server, &super::Keys::project(), &db, &place, &json!({ "path": path }))
        .await
        .map_err(|(_, message)| message)?;
    Ok(saved(&artifact, before))
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tools_tests;

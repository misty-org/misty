use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use database::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use crate::agents::run_control::tool_policy::RunFacts;

pub(crate) mod index;
mod starter;
pub(crate) mod topics;

pub(crate) use starter::start;

use topics::INDEX;

const READ_WAIT: Duration = Duration::from_secs(20);
const PROMPT_WAIT: Duration = Duration::from_secs(5);
const MIRROR: &str = "agent-memory";
const PROJECT_MIRROR: &str = "project";
const PROJECT_SCOPE: &str = "project";
const KNOWN: &str = ".misty-known.json";

pub(crate) const MEMORY_READ: &str = "memory_read";
pub(crate) const MEMORY_WRITE: &str = "memory_write";
pub(crate) const MEMORY_EDIT: &str = "memory_edit";
pub(crate) const MEMORY_FORGET: &str = "memory_forget";
pub(crate) const SPACE_CLAIMS: &str = "space_claims";

pub(crate) const WIRE_NAMES: [&str; 5] = [
    MEMORY_READ,
    MEMORY_WRITE,
    MEMORY_EDIT,
    MEMORY_FORGET,
    SPACE_CLAIMS,
];

const MEMORY_INSTRUCTIONS: &str = "This agent keeps its memory in its Project, encrypted on the Space's server, one folder \
for each person who talks to it: in each, MEMORY.md is the index, one line per topic, and each topic \
is a small Markdown file. You read every person's folder, and you write only into the folder of the \
person who asked you now. Remember what will matter in later chats (decisions, preferences, facts \
about the work and the people) with memory_write, change a topic with memory_edit, drop what is wrong \
or stale with memory_forget, and read a topic in full with memory_read. When two people's memories \
disagree, ask the person in front of you which holds instead of picking one. Keep one topic per \
subject, update a topic rather than adding a near copy, and never put secrets, keys or passwords in \
memory. The Project keeps a memory of its own beside yours, gathered from every member, one folder per \
person in the same shape: pass scope \"project\" to any memory tool to read it or to write into the asking \
person's folder there. Keep what is about the Project itself (how it builds and ships, its decisions and \
conventions) in the Project's memory, and what is about your own work with these people in yours.";

const CLAIMS_INSTRUCTIONS: &str =
    "space_claims lists the files other members' agents are changing \
in this Space right now; check it before changing files others may be working on.";

#[derive(Clone)]
pub(crate) struct Place {
    pub(crate) project: String,
    pub(crate) space: String,
    pub(crate) agent: String,
    pub(crate) by: String,
    pub(crate) run: String,
    pub(crate) person: String,
    pub(crate) conversation: String,
}

impl Place {
    pub(crate) fn for_project(&self) -> Place {
        Place {
            agent: String::new(),
            ..self.clone()
        }
    }

    fn is_project(&self) -> bool {
        self.agent.is_empty()
    }

    fn what(&self) -> &'static str {
        if self.is_project() {
            "the Project's memory"
        } else {
            "this agent's memory"
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(crate) struct MemoryFile {
    #[serde(default)]
    pub person: String,
    #[serde(default)]
    pub person_name: String,
    #[serde(default)]
    pub version: i64,
    pub name: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub updated_by: String,
    #[serde(skip)]
    pub slot: String,
}

struct Mirrored {
    place: Place,
    dir: PathBuf,
    project_dir: PathBuf,
    store: Store,
}

static MIRRORED: LazyLock<Mutex<HashMap<String, Mirrored>>> = LazyLock::new(Default::default);

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub(crate) fn place_in(run_id: &str, body: &Value) -> Option<Place> {
    let project = body["agent_memory"]["project_id"]
        .as_str()
        .filter(|id| safe_id(id))?;
    let agent = body["agent_id"].as_str().filter(|id| safe_id(id))?;
    let by = body["agent_memory"]["by"]
        .as_str()
        .map(|name| topics::one_line(name, 80))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Someone".into());
    let id_of = |key: &str| {
        body["agent_memory"][key]
            .as_str()
            .filter(|id| safe_id(id))
            .unwrap_or("")
            .to_string()
    };
    Some(Place {
        project: project.to_string(),
        space: id_of("space_id"),
        agent: agent.to_string(),
        by,
        run: run_id.to_string(),
        person: id_of("person"),
        conversation: id_of("conversation_id"),
    })
}

pub(crate) fn place_of(run_id: &str) -> Option<Place> {
    let body = super::runs::request_of(run_id)?;
    place_in(run_id, &body)
}

fn in_space(run_id: &str) -> bool {
    super::runs::request_of(run_id).is_some_and(|body| {
        body["engine"]["space"]
            .as_str()
            .is_some_and(|space| !space.is_empty())
    })
}

fn mirror_dir(place: &Place) -> Option<PathBuf> {
    file_access::paths::misty_home_dir().map(|home| {
        let dir = home.join(MIRROR).join(&place.project).join(&place.agent);
        let dir = if place.conversation.is_empty() {
            dir
        } else {
            dir.join(&place.conversation)
        };
        if place.person.is_empty() {
            dir
        } else {
            dir.join(&place.person)
        }
    })
}

pub(crate) fn instructions(run_id: &str) -> Option<String> {
    let memory = place_of(run_id).map(|_| MEMORY_INSTRUCTIONS);
    let claims = in_space(run_id).then_some(CLAIMS_INSTRUCTIONS);
    let text: Vec<&str> = memory.into_iter().chain(claims).collect();
    (!text.is_empty()).then(|| text.join(" "))
}

pub(crate) fn internal_name(run_id: &str, wire: &str) -> Option<&'static str> {
    let internal = match wire {
        MEMORY_READ => "memory.read",
        MEMORY_WRITE => "memory.write",
        MEMORY_EDIT => "memory.edit",
        MEMORY_FORGET => "memory.forget",
        SPACE_CLAIMS => "space.claims",
        _ => return None,
    };
    let offered = if wire == SPACE_CLAIMS {
        in_space(run_id)
    } else {
        place_of(run_id).is_some()
    };
    offered.then_some(internal)
}

fn topic_schema(description: &str) -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": 200, "description": description })
}

fn scope_schema() -> Value {
    json!({
        "type": "string",
        "enum": ["agent", PROJECT_SCOPE],
        "description": "\"agent\" (the default) for this agent's own memory, \"project\" for the Project's memory, which every member's agents read.",
    })
}

pub(crate) fn offered(run_id: &str) -> Vec<Value> {
    let mut tools = Vec::new();
    if place_of(run_id).is_some() {
        tools.push(json!({
            "name": MEMORY_READ,
            "description": "Read this agent's memory, or with scope \"project\" the Project's: without a topic, MEMORY.md (the index, one line per topic) and the topic files; with one, that topic in full.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "topic": topic_schema("The topic's file name, such as \"deploy-notes.md\", or its title."),
                    "scope": scope_schema(),
                },
            },
            "annotations": { "readOnlyHint": true },
        }));
        tools.push(json!({
            "name": MEMORY_WRITE,
            "description": "Save a topic to this agent's memory, shared with everyone in its Project who uses the agent, or with scope \"project\" to the Project's memory, which every member's agents read. It goes into the asking person's folder. A title that is already a topic replaces it. Keeps MEMORY.md's line for the topic current.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["title", "body"],
                "properties": {
                    "title": { "type": "string", "minLength": 1, "maxLength": 120, "description": "A short title; the file is named after it." },
                    "body": { "type": "string", "minLength": 1, "maxLength": 60000, "description": "The topic in Markdown." },
                    "hook": { "type": "string", "maxLength": 200, "description": "One line for MEMORY.md saying what the topic holds. Taken from the body when left out." },
                    "tags": {
                        "type": "array",
                        "maxItems": 10,
                        "items": { "type": "string", "minLength": 1, "maxLength": 40 },
                    },
                    "scope": scope_schema(),
                },
            },
        }));
        tools.push(json!({
            "name": MEMORY_EDIT,
            "description": "Change a topic in this agent's memory (or with scope \"project\" the Project's): replace one passage (find, which must appear exactly once, and replace) or the whole body. hook changes its line in MEMORY.md.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["topic"],
                "properties": {
                    "topic": topic_schema("The topic's file name or title."),
                    "find": { "type": "string", "minLength": 1, "maxLength": 20000 },
                    "replace": { "type": "string", "maxLength": 60000 },
                    "body": { "type": "string", "minLength": 1, "maxLength": 60000, "description": "The topic's whole new body, in place of find and replace." },
                    "hook": { "type": "string", "maxLength": 200 },
                    "scope": scope_schema(),
                },
            },
        }));
        tools.push(json!({
            "name": MEMORY_FORGET,
            "description": "Forget a topic: its file leaves this agent's memory (or with scope \"project\" the Project's) and its line leaves MEMORY.md.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["topic"],
                "properties": {
                    "topic": topic_schema("The topic's file name or title."),
                    "scope": scope_schema(),
                },
            },
        }));
    }
    if in_space(run_id) {
        tools.push(json!({
            "name": SPACE_CLAIMS,
            "description": "List the files other members' agents in this Space are changing right now, with whose agent it is and what it is doing. Paths are relative to each agent's own folder.",
            "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} },
            "annotations": { "readOnlyHint": true },
        }));
    }
    tools
}

fn own(place: &Place, files: &[MemoryFile]) -> Vec<MemoryFile> {
    files
        .iter()
        .filter(|file| place.person.is_empty() || file.person == place.person)
        .cloned()
        .collect()
}

fn others(place: &Place, files: &[MemoryFile]) -> Vec<MemoryFile> {
    if place.person.is_empty() {
        return Vec::new();
    }
    files
        .iter()
        .filter(|file| file.person != place.person)
        .cloned()
        .collect()
}

fn others_indexes(place: &Place, files: &[MemoryFile]) -> String {
    let mut parts = Vec::new();
    for file in others(place, files) {
        if file.name != INDEX || file.content.trim().is_empty() {
            continue;
        }
        let name = if file.person_name.trim().is_empty() {
            "Someone"
        } else {
            file.person_name.trim()
        };
        parts.push(format!(
            "## {name}'s folder\n\n{}",
            topics::capped(&file.content)
        ));
    }
    parts.join("\n\n")
}

const WRITE_ATTEMPTS: usize = 3;

enum PutError {
    Stale,
    Failed(String),
}

impl From<PutError> for String {
    fn from(error: PutError) -> Self {
        match error {
            PutError::Stale => {
                "Someone else changed this memory at the same moment. Try again.".into()
            }
            PutError::Failed(message) => message,
        }
    }
}

pub(crate) async fn files_of(place: &Place) -> Result<Vec<MemoryFile>, String> {
    let opened = tokio::time::timeout(
        READ_WAIT,
        crate::project_repo::memory::list(&place.project, &place.agent),
    )
    .await
    .map_err(|_| format!("Misty couldn't fetch {} in time. Try again in a moment.", place.what()))??;
    Ok(opened
        .into_iter()
        .filter(|file| file.topic == INDEX || topics::good_file(&file.topic))
        .map(|file| MemoryFile {
            person: file.person,
            person_name: file.person_name,
            version: file.version,
            name: file.topic,
            content: file.content,
            updated_at: file.updated_at,
            updated_by: file.updated_by,
            slot: file.slot,
        })
        .collect())
}

fn asker(place: &Place) -> Result<String, String> {
    if !place.person.is_empty() {
        return Ok(place.person.clone());
    }
    Ok(crate::server_api::active()?.account().to_owned())
}

async fn put(
    place: &Place,
    files: &[MemoryFile],
    name: &str,
    content: &str,
) -> Result<(), PutError> {
    let person = asker(place).map_err(PutError::Failed)?;
    let existing = files
        .iter()
        .find(|file| file.person == person && file.name == name);
    let (slot, base_version) = match existing {
        Some(file) => (file.slot.clone(), file.version),
        None => (crate::project_repo::memory::new_slot(), 0),
    };
    match crate::project_repo::memory::put(
        &place.project,
        &place.agent,
        &person,
        &slot,
        name,
        content,
        &place.by,
        base_version,
    )
    .await
    {
        Ok(()) => Ok(()),
        Err(crate::project_repo::memory::MemoryError::Stale) => Err(PutError::Stale),
        Err(crate::project_repo::memory::MemoryError::Failed(message)) => {
            Err(PutError::Failed(message))
        }
    }
}

async fn remove(place: &Place, files: &[MemoryFile], name: &str) -> Result<(), String> {
    let person = asker(place)?;
    let Some(file) = files
        .iter()
        .find(|file| file.person == person && file.name == name)
    else {
        return Ok(());
    };
    match crate::project_repo::memory::remove(
        &place.project,
        &place.agent,
        &person,
        &file.slot,
        file.version,
    )
    .await
    {
        Ok(()) => Ok(()),
        Err(crate::project_repo::memory::MemoryError::Stale) => Err(PutError::Stale.into()),
        Err(crate::project_repo::memory::MemoryError::Failed(message)) => Err(message),
    }
}

fn found<'a>(files: &'a [MemoryFile], name: &str) -> Option<&'a MemoryFile> {
    files.iter().find(|file| file.name == name)
}

fn index_text(files: &[MemoryFile]) -> String {
    found(files, INDEX)
        .map(|file| file.content.clone())
        .unwrap_or_default()
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn signed(place: &Place) -> String {
    if place.run.is_empty() {
        place.by.clone()
    } else {
        format!("{}, run {}", place.by, place.run)
    }
}

fn text_arg<'a>(input: &'a Value, name: &str) -> Option<&'a str> {
    input[name].as_str()
}

fn tags_arg(input: &Value) -> Vec<String> {
    input["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|tag| topics::one_line(tag, 40))
        .filter(|tag| !tag.is_empty())
        .take(10)
        .collect()
}

fn refused(code: &str, message: impl Into<String>) -> (String, String) {
    (code.to_string(), message.into())
}

fn store_of(app: &AppHandle) -> Store {
    app.state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store()
}

pub(crate) async fn call(
    app: &AppHandle,
    facts: &RunFacts,
    name: &str,
    input: Value,
) -> Result<Value, (String, String)> {
    let Some(place) = place_of(&facts.run_id) else {
        return Err(refused(
            "memory_unavailable",
            "This run keeps no agent memory: only an agent's own chats in its Project do.",
        ));
    };
    let place = match input["scope"].as_str() {
        None | Some("") | Some("agent") => place,
        Some(PROJECT_SCOPE) => place.for_project(),
        Some(_) => {
            return Err(refused(
                "memory_refused",
                "scope is \"agent\" or \"project\". Nothing was changed.",
            ))
        }
    };
    let done = match name {
        "memory.read" => read(&place, &input).await,
        "memory.write" => write(&place, &input).await,
        "memory.edit" => edit(&place, &input).await,
        "memory.forget" => forget(&place, text_arg(&input, "topic").unwrap_or("")).await,
        _ => Err(format!("There is no tool named {name}.")),
    };
    if name != "memory.read" && done.is_ok() {
        index::refresh_soon(store_of(app), &place.project, &place.agent);
    }
    done.map_err(|message| refused("memory_refused", message))
}

async fn read(place: &Place, input: &Value) -> Result<Value, String> {
    let files = files_of(place).await?;
    let mine = own(place, &files);
    let index_text = index_text(&mine);
    let topic = text_arg(input, "topic").unwrap_or("").trim();
    if topic.is_empty() {
        let names: Vec<String> = mine
            .iter()
            .filter(|file| file.name != INDEX)
            .map(|file| file.name.clone())
            .collect();
        let shown = if index_text.trim().is_empty() {
            format!("The folder of the person asking has nothing in {} yet.", place.what())
        } else {
            index_text
        };
        let theirs = others_indexes(place, &files);
        return Ok(json!({ "index": shown, "topics": names, "others": theirs }));
    }
    let file = topics::topic_file(topic, &index_text)?;
    if let Some(found) = found(&mine, &file) {
        return Ok(json!({ "topic": file, "text": found.content }));
    }
    let theirs = others(place, &files);
    if let Some(found) = theirs.iter().find(|candidate| candidate.name == file) {
        return Ok(json!({ "topic": file, "person": found.person_name, "text": found.content }));
    }
    Err(format!(
        "There's no topic {file} in {}. memory_read without a topic lists them.",
        place.what()
    ))
}

async fn write(place: &Place, input: &Value) -> Result<Value, String> {
    let title = topics::one_line(text_arg(input, "title").unwrap_or(""), 120);
    let body = text_arg(input, "body").unwrap_or("").trim().to_string();
    if title.is_empty() || body.is_empty() {
        return Err("memory_write needs a title and a body. Nothing was saved.".into());
    }
    for attempt in 0..WRITE_ATTEMPTS {
        let files = files_of(place).await?;
        let mine = own(place, &files);
        let index_text = index_text(&mine);
        let file = topics::topic_file(&title, &index_text)?;
        let text = topics::written(&title, &now(), &signed(place), &tags_arg(input), &body);
        topics::topic_fits(&text)?;
        let hook = text_arg(input, "hook")
            .map(|hook| topics::one_line(hook, 150))
            .filter(|hook| !hook.is_empty())
            .unwrap_or_else(|| topics::hook_of(&body));
        let next_index = topics::with_line(
            &index_text,
            &file,
            &topics::index_line(&title, &file, &hook),
        );
        topics::index_fits(&next_index)?;
        let replaced = found(&mine, &file).is_some();
        let done = async {
            put(place, &files, &file, &text).await?;
            if next_index != index_text {
                put(place, &files, INDEX, &next_index).await?;
            }
            Ok::<(), PutError>(())
        }
        .await;
        match done {
            Ok(()) => return Ok(json!({ "ok": true, "topic": file, "replaced": replaced })),
            Err(PutError::Stale) if attempt + 1 < WRITE_ATTEMPTS => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(PutError::Stale.into())
}

async fn edit(place: &Place, input: &Value) -> Result<Value, String> {
    for attempt in 0..WRITE_ATTEMPTS {
        let files = files_of(place).await?;
        let mine = own(place, &files);
        let index_text = index_text(&mine);
        let file = topics::topic_file(text_arg(input, "topic").unwrap_or(""), &index_text)?;
        let Some(text) = found(&mine, &file).map(|found| found.content.clone()) else {
            return Err(format!(
                "There's no topic {file} in the asking person's folder. memory_write makes a new one."
            ));
        };
        let topic = topics::split(&text);
        let body = match (text_arg(input, "body"), text_arg(input, "find")) {
            (Some(_), Some(_)) => {
                return Err(
                    "Give either body or find and replace, not both. Nothing was changed.".into(),
                )
            }
            (Some(body), None) => body.trim().to_string(),
            (None, Some(find)) => {
                let replace = text_arg(input, "replace").unwrap_or("");
                match topic.body.matches(find).count() {
                    0 => {
                        return Err(format!(
                            "{file} doesn't contain that passage. Read it with memory_read first. Nothing was changed."
                        ))
                    }
                    1 => topic.body.replacen(find, replace, 1),
                    many => {
                        return Err(format!(
                            "That passage appears {many} times in {file}; give more of it so it appears once. Nothing was changed."
                        ))
                    }
                }
            }
            (None, None) => {
                if text_arg(input, "hook").is_none() {
                    return Err(
                        "Say what to change: find and replace, body, or hook. Nothing was changed."
                            .into(),
                    );
                }
                topic.body.clone()
            }
        };
        if body.trim().is_empty() {
            return Err(
                "A topic can't be empty; forget it with memory_forget instead. Nothing was changed."
                    .into(),
            );
        }
        let next = topics::restamped(&topic, &file, &now(), &signed(place), &body);
        topics::topic_fits(&next)?;
        let mut next_index = None;
        if let Some(hook) = text_arg(input, "hook") {
            let title = topics::title_of(&topics::split(&next).front, &file);
            let changed =
                topics::with_line(&index_text, &file, &topics::index_line(&title, &file, hook));
            topics::index_fits(&changed)?;
            if changed != index_text {
                next_index = Some(changed);
            }
        }
        let done = async {
            put(place, &files, &file, &next).await?;
            if let Some(next_index) = &next_index {
                put(place, &files, INDEX, next_index).await?;
            }
            Ok::<(), PutError>(())
        }
        .await;
        match done {
            Ok(()) => return Ok(json!({ "ok": true, "topic": file })),
            Err(PutError::Stale) if attempt + 1 < WRITE_ATTEMPTS => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(PutError::Stale.into())
}

async fn forget(place: &Place, topic: &str) -> Result<Value, String> {
    for attempt in 0..WRITE_ATTEMPTS {
        let files = files_of(place).await?;
        let mine = own(place, &files);
        let index_text = index_text(&mine);
        let file = topics::topic_file(topic, &index_text)?;
        let exists = found(&mine, &file).is_some();
        let listed = topics::listed(&index_text, &file);
        if !exists && !listed {
            return Err(format!(
                "There's no topic {file} in the asking person's folder."
            ));
        }
        if exists {
            remove(place, &files, &file).await?;
        }
        if !listed {
            return Ok(json!({ "ok": true, "forgot": file }));
        }
        match put(
            place,
            &files,
            INDEX,
            &topics::without_line(&index_text, &file),
        )
        .await
        {
            Ok(()) => return Ok(json!({ "ok": true, "forgot": file })),
            Err(PutError::Stale) if attempt + 1 < WRITE_ATTEMPTS => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(PutError::Stale.into())
}

pub(crate) async fn forget_from_view(
    store: &Store,
    project: &str,
    agent: &str,
    note_id: &str,
) -> Result<(), String> {
    let gone = || "This memory note is no longer available.".to_string();
    let rest = note_id.strip_prefix(index::NOTE_PREFIX).ok_or_else(gone)?;
    let (person, file) = rest.split_once('/').ok_or_else(gone)?;
    if !topics::good_file(file) || !safe_id(person) || !safe_id(project) || !safe_id(agent) {
        return Err(gone());
    }
    let place = Place {
        project: project.to_string(),
        space: String::new(),
        agent: agent.to_string(),
        by: String::new(),
        run: String::new(),
        person: person.to_string(),
        conversation: String::new(),
    };
    forget(&place, file).await?;
    index::refresh(store, project, agent).await
}

pub(crate) async fn memory_note(body: &Value, engine: &str, resumed: bool) -> Option<String> {
    if resumed {
        return None;
    }
    let place = place_in("", body)?;
    let Ok(Ok(files)) = tokio::time::timeout(PROMPT_WAIT, files_of(&place)).await else {
        return None;
    };
    let mut parts = Vec::new();
    if engine != "claude" {
        let capped = topics::capped(&index_text(&own(&place, &files)));
        if !capped.trim().is_empty() {
            parts.push(format!(
                "# Your memory\nThis is MEMORY.md, the index of what you remember from the person \
asking you now, in the Project. Read a topic in full with memory_read before relying on its line.\n\n{capped}"
            ));
        }
    }
    let theirs = others_indexes(&place, &files);
    if !theirs.trim().is_empty() {
        parts.push(format!(
            "# What you remember from others here\nThese are the indexes of the other people's \
folders in your memory. Read a topic with memory_read; when it disagrees with the person asking, ask \
them which holds.\n\n{theirs}"
        ));
    }
    if let Some(project) = project_note(&place).await {
        parts.push(project);
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

async fn project_note(place: &Place) -> Option<String> {
    let project = place.for_project();
    let Ok(Ok(files)) = tokio::time::timeout(PROMPT_WAIT, files_of(&project)).await else {
        return None;
    };
    project_indexes(&project, &files)
}

pub(crate) fn project_indexes(project: &Place, files: &[MemoryFile]) -> Option<String> {
    let mine = topics::capped(&index_text(&own(project, files)));
    let theirs = others_indexes(project, files);
    if mine.trim().is_empty() && theirs.trim().is_empty() {
        return None;
    }
    let mut text = String::from(
        "# The Project's memory\nWhat every member's agents keep about this Project, one folder per \
person. Read a topic in full with memory_read and scope \"project\" before relying on its line; when \
folders disagree, ask the person in front of you which holds.",
    );
    if !mine.trim().is_empty() {
        text.push_str(&format!("\n\n## The asking person's folder\n\n{mine}"));
    }
    if !theirs.trim().is_empty() {
        text.push_str(&format!("\n\n{theirs}"));
    }
    Some(text)
}

fn sha_of(content: &[u8]) -> String {
    hex::encode(Sha256::digest(content))
}

fn read_known(dir: &std::path::Path) -> BTreeMap<String, String> {
    file_access::fs::read(dir.join(KNOWN))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_known(dir: &std::path::Path, known: &BTreeMap<String, String>) {
    if let Ok(bytes) = serde_json::to_vec(known) {
        let _ = file_access::fs::write(dir.join(KNOWN), bytes);
    }
}

fn local_files(dir: &std::path::Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let Ok(entries) = file_access::fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name != INDEX && !topics::good_file(&name) {
            continue;
        }
        if let Ok(bytes) = file_access::fs::read(entry.path()) {
            found.insert(name, bytes);
        }
    }
    found
}

fn fill_mirror(dir: &std::path::Path, files: &[MemoryFile]) -> Result<(), String> {
    file_access::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let known = read_known(dir);
    let local = local_files(dir);
    let mut next = BTreeMap::new();
    for file in files {
        let sha = sha_of(file.content.as_bytes());
        if local.get(&file.name).map(|bytes| sha_of(bytes)) != Some(sha.clone()) {
            file_access::fs::write(dir.join(&file.name), file.content.as_bytes())
                .map_err(|error| error.to_string())?;
        }
        next.insert(file.name.clone(), sha);
    }
    for name in known.keys() {
        if !next.contains_key(name) && local.contains_key(name) {
            let _ = file_access::fs::remove_file(dir.join(name));
        }
    }
    write_known(dir, &next);
    Ok(())
}

pub(crate) async fn before_turn(app: &AppHandle, run_id: &str, body: &Value, engine: &str) {
    if engine != "claude" {
        return;
    }
    let Some(place) = place_in(run_id, body) else {
        return;
    };
    let Some(dir) = mirror_dir(&place) else {
        return;
    };
    if let Ok(Ok(files)) = tokio::time::timeout(PROMPT_WAIT, files_of(&place)).await {
        let (dir, files) = (dir.clone(), own(&place, &files));
        let _ = tokio::task::spawn_blocking(move || fill_mirror(&dir, &files)).await;
    } else {
        let _ = file_access::fs::create_dir_all(&dir);
    }
    let project = place.for_project();
    let project_dir = dir.join(PROJECT_MIRROR);
    if let Ok(Ok(files)) = tokio::time::timeout(PROMPT_WAIT, files_of(&project)).await {
        let (project_dir, files) = (project_dir.clone(), own(&project, &files));
        let _ = tokio::task::spawn_blocking(move || fill_mirror(&project_dir, &files)).await;
    } else {
        let _ = file_access::fs::create_dir_all(&project_dir);
    }
    MIRRORED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            run_id.to_owned(),
            Mirrored {
                place,
                dir,
                project_dir,
                store: store_of(app),
            },
        );
}

pub(crate) fn after_turn(run_id: &str) {
    let Some(mirrored) = MIRRORED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(run_id)
    else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let project = mirrored.place.for_project();
        push_back(&mirrored.place, mirrored.dir.clone(), &mirrored.store).await;
        push_back(&project, mirrored.project_dir.clone(), &mirrored.store).await;
    });
}

async fn push_back(place: &Place, dir: PathBuf, store: &Store) {
    let read_dir = dir.clone();
    let Ok((known, local)) =
        tokio::task::spawn_blocking(move || (read_known(&read_dir), local_files(&read_dir))).await
    else {
        return;
    };
    let mut next = known.clone();
    let mut changed = false;
    let current = files_of(place).await.unwrap_or_default();
    for (name, bytes) in &local {
        let sha = sha_of(bytes);
        if known.get(name) == Some(&sha) {
            continue;
        }
        let Ok(content) = String::from_utf8(bytes.clone()) else {
            continue;
        };
        if put(place, &current, name, &content).await.is_ok() {
            next.insert(name.clone(), sha);
            changed = true;
        }
    }
    for name in known.keys() {
        if !local.contains_key(name) && remove(place, &current, name).await.is_ok() {
            next.remove(name);
            changed = true;
        }
    }
    if changed {
        let _ = tokio::task::spawn_blocking(move || write_known(&dir, &next)).await;
        index::refresh_soon(store.clone(), &place.project, &place.agent);
    }
}

pub(crate) fn claude_memory_dir(req: &super::SendRequest) -> Option<String> {
    let token = super::mcp::token_in(req.mcp_servers.as_ref())?;
    let run = super::mcp::run_of(&token)?;
    let place = place_of(&run)?;
    let dir = mirror_dir(&place)?;
    file_access::fs::create_dir_all(&dir).ok()?;
    Some(dir.to_string_lossy().into_owned())
}

pub(crate) fn run_dirs(run_id: &str) -> Vec<String> {
    let Some(place) = place_of(run_id) else {
        return Vec::new();
    };
    let Some(dir) = mirror_dir(&place) else {
        return Vec::new();
    };
    if file_access::fs::create_dir_all(&dir).is_err() {
        return Vec::new();
    }
    vec![dir.to_string_lossy().into_owned()]
}

#[cfg(test)]
#[path = "agent_memory_tests.rs"]
mod tests;

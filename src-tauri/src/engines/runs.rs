use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::agents::run_control::engine_modes;
use crate::agents::run_control::tool_policy::RunFacts;
use crate::app::runtime::MistyRuntime;

use super::bridge;
use super::run_prompt::{
    agent_note, history_note, kit_note, save_files, save_images, system_text, turn_text, work_note,
    BROWSER_NOTE,
};
use super::{store, support};

#[path = "runs_notes.rs"]
mod notes;
use notes::note;

struct LiveRun {
    body: Value,
    engine: String,
    account: String,
    conversation: String,
    folder: String,
    images: Vec<PathBuf>,
    parked: bool,
    warm: bool,
}

static LIVE: LazyLock<Mutex<HashMap<String, LiveRun>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static STOPPED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

fn live() -> std::sync::MutexGuard<'static, HashMap<String, LiveRun>> {
    LIVE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn request_of(run_id: &str) -> Option<Value> {
    let held = live();
    held.get(&bridge::chat_run_of(run_id))
        .or_else(|| held.get(run_id))
        .map(|run| run.body.clone())
}

pub(crate) fn adopt(
    run_id: &str,
    body: Value,
    engine: &str,
    account: &str,
    conversation: &str,
    folder: &str,
) {
    live().entry(run_id.to_owned()).or_insert_with(|| LiveRun {
        body,
        engine: engine.to_owned(),
        account: account.to_owned(),
        conversation: conversation.to_owned(),
        folder: folder.to_owned(),
        images: Vec::new(),
        parked: false,
        warm: false,
    });
}

pub(crate) fn folder_of(run_id: &str) -> Option<PathBuf> {
    let held = live();
    held.get(&bridge::chat_run_of(run_id))
        .or_else(|| held.get(run_id))
        .map(|run| PathBuf::from(&run.folder))
}

pub(crate) fn wants(body: &Value) -> bool {
    body["engine"]["id"].as_str().is_some_and(super::is_engine)
}

pub(crate) fn engine_busy(engine: &str) -> bool {
    live()
        .values()
        .any(|run| run.engine == engine && !run.parked)
}

pub(crate) fn is_live(run_id: &str) -> bool {
    live().get(run_id).is_some_and(|run| !run.parked)
}

pub(crate) fn cancel(run_id: &str) -> bool {
    if !is_live(run_id) {
        return false;
    }
    STOPPED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(run_id.to_string());
    if super::claude_core::stop(run_id) {
        return true;
    }
    if super::acp_core::stop(run_id) {
        return true;
    }
    if super::codex_core::stop(run_id) {
        return true;
    }
    bridge::cancel(run_id);
    true
}

pub fn stop_all() {
    let runs: Vec<String> = live()
        .iter()
        .filter(|(_, run)| !run.parked)
        .map(|(id, _)| id.clone())
        .collect();
    for run in runs {
        cancel(&run);
    }
    super::claude_core::close_all();
    super::acp_core::close_all();
    super::codex_core::close_all();
}

pub fn stop_parked() {
    super::claude_core::close_all();
    super::acp_core::close_all();
    super::codex_core::close_all();
}

pub(crate) fn install(app: &AppHandle) -> Result<support::EngineState, String> {
    let _ = APP.set(app.clone());
    let runtime = app.state::<MistyRuntime>();
    let store = runtime.environment.store();
    let emit = bridge::Bridge::install(app, note);
    support::EngineState::open(&store, &runtime.environment.misty_root(), emit)
}

static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

pub(crate) fn app() -> Option<AppHandle> {
    APP.get().cloned()
}

pub(crate) async fn start(app: &AppHandle, run_id: String, body: Value) -> Result<(), String> {
    let run = run_id.clone();
    let started = launch(app, run_id, body).await;
    if started.is_err() {
        super::thread_turns::end(app, &run);
        super::agent_memory::after_turn(&run);
    }
    started
}

async fn add_shared_servers(servers: &mut Option<Value>, engine: &str, chosen: &Value) {
    let names: Vec<String> = chosen
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    let Some(servers) = servers.as_mut().and_then(Value::as_object_mut) else {
        return;
    };
    if names.is_empty() {
        return;
    }
    let engine = engine.to_string();
    let shared = tokio::task::spawn_blocking(move || {
        crate::config::mcp::shared_servers(&engine, &names)
    })
    .await
    .unwrap_or_default();
    for (name, server) in shared {
        servers.entry(name).or_insert(server);
    }
}

async fn launch(app: &AppHandle, run_id: String, body: Value) -> Result<(), String> {
    let engine = body["engine"]["id"]
        .as_str()
        .filter(|id| super::is_engine(id))
        .ok_or("That engine has no adapter.")?
        .to_string();
    support::state().ok_or_else(super::not_ready)?;
    let facts = RunFacts::of_request(&run_id, &body);
    let db = app.state::<MistyRuntime>().environment.store();
    let conversation = body["conversation_id"].as_str().unwrap_or("").to_string();
    let fresh = body["engine"]["fresh"].as_bool() == Some(true);
    let resumed_session = body["engine"]["session_id"]
        .as_str()
        .filter(|id| !id.is_empty() && body["resumed_from"].is_string())
        .map(str::to_owned);
    let agent = if body["agent_memory"].is_object() {
        facts.agent_id.clone()
    } else {
        String::new()
    };
    let (folder, session) = {
        let (db, account, conversation, engine, run) = (
            db.clone(),
            facts.account.clone(),
            conversation.clone(),
            engine.clone(),
            run_id.clone(),
        );
        tokio::task::spawn_blocking(move || -> Result<_, String> {
            let folder = super::chat_folder::for_run(&db, &account, &conversation, &agent, &run)?;
            let folder_text = folder.to_string_lossy().into_owned();
            let session = if fresh {
                let _ = store::forget_session(&db, &account, &conversation);
                None
            } else if resumed_session.is_some() {
                resumed_session
            } else {
                store::session(&db, &account, &conversation, &engine, &folder_text)
            };
            Ok((folder, session))
        })
        .await
        .map_err(|error| error.to_string())??
    };
    let folder_text = folder.to_string_lossy().into_owned();
    if !::files::fs::is_dir(&folder) {
        return Err("This chat's folder is gone.".into());
    }
    let engine_impl = super::engine_by_id(&engine).ok_or("That engine has no adapter.")?;
    let permission = engine_modes::launch_for(engine_impl.as_ref(), &body)?;
    let allowed_tools = engine_modes::engine_tools(engine_impl.as_ref(), &facts)?;
    let pick = |name: &str| {
        body["engine"][name]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    let images = save_images(&body["attachments"]);
    let typed = body["prompt"].as_str().unwrap_or("");
    let prompt = turn_text(
        typed,
        &save_files(&body["attachments"], &run_id),
        &body["engine"]["teammates"],
    );
    let fresh = session.is_none();
    let project = {
        let from_agent = body["agent_memory"]["project_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        if from_agent.is_empty() && !conversation.is_empty() {
            let (db, account, conversation) =
                (db.clone(), facts.account.clone(), conversation.clone());
            tokio::task::spawn_blocking(move || {
                super::chat_folder::project_of(&db, &account, &conversation)
            })
            .await
            .ok()
            .flatten()
            .unwrap_or_default()
        } else {
            from_agent
        }
    };
    super::agent_memory::before_turn(app, &run_id, &body, &engine).await;
    let system = system_text([
        agent_note(&body["agent"]),
        kit_note(&body["agent_kit"]),
        Some(work_note(
            body["project_name"].as_str().unwrap_or(""),
            !project.is_empty(),
        )),
        Some(BROWSER_NOTE.to_string()),
        super::agent_memory::memory_note(&body, &engine, !fresh).await,
        if fresh {
            history_note(&body["history_turns"])
        } else {
            None
        },
    ]);
    let conversation_text = conversation.clone();
    live().insert(
        run_id.clone(),
        LiveRun {
            body: body.clone(),
            engine: engine.clone(),
            account: facts.account.clone(),
            conversation: conversation.clone(),
            folder: folder_text.clone(),
            images: images.clone(),
            parked: false,
            warm: false,
        },
    );
    let core_acp = super::acp_core::flavor_of(&engine).is_some() && allowed_tools.is_none();
    let core_codex = engine == "codex" && allowed_tools.is_none();
    bridge::open(&run_id, engine == "claude" || core_acp || core_codex);
    if facts.parent_run_id.is_empty() && !conversation_text.is_empty() {
        super::thread_turns::begin(app, &run_id, &facts.account, &conversation_text, &folder).await;
    }
    let limits = super::core_runner::limits_of(&body);
    let mut mcp_servers = super::mcp::servers_for(app, &run_id).await;
    if !limits.hosted {
        add_shared_servers(&mut mcp_servers, &engine, &body["agent_kit"]["mcp_servers"]).await;
    }
    if engine == "agy" {
        let servers = tokio::task::spawn_blocking(|| crate::config::mcp::server_names(Some("agy")))
            .await
            .map_err(|error| error.to_string())?;
        if let Some(refusal) = limits.antigravity_refusal(&servers) {
            bridge::fail(&run_id, &refusal);
            return Ok(());
        }
    }
    let key: Vec<String> = ["browser", "computer_use"]
        .into_iter()
        .filter(|flag| body[*flag].as_bool() == Some(true))
        .map(str::to_string)
        .collect();
    if engine == "claude" {
        let started = super::claude_core::launch(super::claude_core::Launch {
            run_id: run_id.clone(),
            account: facts.account.clone(),
            conversation: conversation_text.clone(),
            folder: folder_text,
            session,
            prompt,
            images: images
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            model: pick("model"),
            effort: pick("effort"),
            permission: permission.to_string(),
            sandboxed: engine_impl.folder_sandbox(),
            mcp_servers,
            allowed_tools,
            system,
            key,
            runner: super::core_runner::RunnerOptions::of(&run_id, &body),
        })
        .await;
        if let Err(error) = started {
            bridge::fail(&run_id, &error);
        }
        return Ok(());
    }
    if core_codex {
        let started = super::codex_core::launch(super::codex_core::Launch {
            run_id: run_id.clone(),
            account: facts.account.clone(),
            conversation: conversation_text.clone(),
            folder: folder_text,
            session,
            prompt,
            images: images
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            model: pick("model"),
            effort: pick("effort"),
            permission: permission.to_string(),
            mcp_servers,
            system,
            key,
            runner: super::core_runner::RunnerOptions::of(&run_id, &body),
        })
        .await;
        if let Err(error) = started {
            bridge::fail(&run_id, &error);
        }
        return Ok(());
    }
    if core_acp {
        let started = super::acp_core::launch(super::acp_core::Launch {
            engine: if engine == "grok" { "grok" } else { "agy" },
            run_id: run_id.clone(),
            account: facts.account.clone(),
            conversation: conversation_text.clone(),
            folder: folder_text,
            session,
            prompt,
            images: images
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            model: pick("model"),
            effort: pick("effort"),
            permission: permission.to_string(),
            sandboxed: engine_impl.folder_sandbox(),
            mcp_servers,
            system,
            key,
            runner: super::core_runner::RunnerOptions::of(&run_id, &body),
        })
        .await;
        if let Err(error) = started {
            bridge::fail(&run_id, &error);
        }
        return Ok(());
    }
    bridge::fail(&run_id, "That engine has no adapter.");
    Ok(())
}

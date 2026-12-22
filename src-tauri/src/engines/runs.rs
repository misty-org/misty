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
#[cfg(desktop)]
#[path = "worker_checkout.rs"]
mod worker_checkout;
use notes::note;

struct LiveRun {
    workspace_revision: Option<String>,
    #[cfg(desktop)]
    account_epoch: u64,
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
        workspace_revision: None,
        #[cfg(desktop)]
        account_epoch: crate::browser::profiles::account_epoch(),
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

#[cfg(desktop)]
pub(super) fn thread_busy(account: &str, conversation: &str) -> bool {
    live().values().any(|r| r.account == account && r.conversation == conversation && !r.parked)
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

pub fn stop_idle() {
    super::claude_core::close_idle();
    super::acp_core::close_idle();
    super::codex_core::close_idle();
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
    start_from(app, run_id, body, None).await
}

pub(crate) async fn start_from(
    app: &AppHandle,
    run_id: String,
    body: Value,
    caller: Option<&str>,
) -> Result<(), String> {
    let run = run_id.clone();
    let started = launch(app, run_id, body, caller).await;
    if started.is_err() {
        super::thread_turns::end(app, &run);
        super::agent_memory::after_turn(&run);
    }
    started
}

async fn add_shared_servers(
    app: &AppHandle,
    servers: &mut Option<Value>,
    engine: &str,
    chosen: &Value,
) {
    let names: Vec<String> = chosen
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    if let Some(map) = servers.as_mut().and_then(Value::as_object_mut) {
        if !names.is_empty() {
            let engine = engine.to_string();
            let shared = tokio::task::spawn_blocking(move || {
                crate::config::mcp::shared_servers(&engine, &names)
            })
            .await
            .unwrap_or_default();
            for (name, server) in shared {
                map.entry(name).or_insert(server);
            }
        }
    }
    super::mcp::rewrite_oauth_servers(app, servers).await;
}

async fn launch(
    app: &AppHandle,
    run_id: String,
    body: Value,
    _caller: Option<&str>,
) -> Result<(), String> {
    #[cfg(desktop)]
    let account_epoch = crate::browser::profiles::account_epoch();
    let engine = body["engine"]["id"]
        .as_str()
        .filter(|id| super::is_engine(id))
        .ok_or("That engine has no adapter.")?
        .to_string();
    support::state().ok_or_else(super::not_ready)?;
    let facts = RunFacts::of_request(&run_id, &body);
    let db = app.state::<MistyRuntime>().environment.store();
    let conversation = body["conversation_id"].as_str().unwrap_or("").to_string();
    if conversation.starts_with("worker_") {
        return Err("Worker checkouts must start from a coordinator.".into());
    }
    if (body.get("worker_repo").is_some() || body.get("worker_base_branch").is_some())
        && body.get("worker_worktree").is_none()
    {
        return Err("A worker repository needs a detached checkout.".into());
    }
    #[cfg(desktop)]
    let checkout = if body.get("worker_worktree").is_some() {
        let checked = crate::config::engine_channels::ensure_enabled(&engine)
            .and_then(|_| worker_checkout::authorized(&run_id, &body, &engine, app));
        let checkout = checked.map_err(|_| worker_checkout::REJECTED.to_owned())?;
        checkout.verify(app).await?;
        Some(checkout)
    } else {
        None
    };
    #[cfg(not(desktop))]
    if body.get("worker_worktree").is_some() {
        return Err("Worker checkouts require Misty desktop.".into());
    }
    let private_files = body["private_attachments"].as_bool() == Some(true);
    let comparison = if body.get("private_worktree").is_some() {
        super::run_prompt::validate_comparison(&body, &engine)?;
        crate::config::engine_channels::ensure_enabled(&engine)?;
        Some(body["private_worktree"].as_str().ok_or("Missing worktree base.")?.to_owned())
    } else if conversation.starts_with("comparison_") {
        return Err("Open the comparison in its original worktree.".into());
    } else {
        None
    };
    let scratch = body["private_scratch"] == true;
    if scratch || conversation.starts_with("scratch_") {
        super::run_prompt::validate_scratch(&body, &engine)?;
        crate::config::engine_channels::ensure_enabled(&engine)?;
    }
    let isolated = private_files || scratch || comparison.is_some();
    if isolated {
        use super::modes::ModeKind;
        let desired = match body["permission_mode"].as_str() {
            Some("supervised") => ModeKind::Asks,
            Some("plan") => ModeKind::Plans,
            _ => return Err("Select supervised or plan mode for a private run.".into()),
        };
        if engine_modes::of_request(&body).map(|mode| mode.kind) != Some(desired) {
            return Err("This CLI cannot enforce the requested private mode.".into());
        }
    }
    let fresh = isolated || body["engine"]["fresh"].as_bool() == Some(true);
    let resumed_session = body["engine"]["session_id"]
        .as_str()
        .filter(|id| !id.is_empty() && body["resumed_from"].is_string())
        .map(str::to_owned);
    let agent = if body["agent_memory"].is_object() {
        facts.agent_id.clone()
    } else {
        String::new()
    };
    // Serialize folder selection with moves until this launch has a live run.
    #[cfg(desktop)]
    let _reservation = (!conversation.is_empty() && body["engine"]["channel"].is_string())
        .then(|| super::thread_workspace::reserve(&facts.account, &conversation))
        .transpose()?;
    #[cfg(desktop)]
    let workspace = super::thread_workspace::select(app, &body, _caller).await?;
    #[cfg(desktop)]
    let requested_workspace_folder = if !isolated
        && comparison.is_none()
        && checkout.is_none()
        && workspace.is_none()
    {
        if let Some(requested) = body["workspace_folder"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let label = _caller.ok_or("That workspace is no longer linked to this window.")?;
            let webview = app
                .get_webview(label)
                .ok_or("That workspace is no longer linked to this window.")?;
            Some(crate::project::workspace_folder(&webview, &facts.account, requested).await?)
        } else {
            None
        }
    } else {
        None
    };
    #[cfg(desktop)]
    let selected_native_session = workspace.as_ref().and_then(|w| w.native_session.clone());
    #[cfg(desktop)]
    if selected_native_session.is_some() && fresh {
        return Err("The private thread or computer changed. Reopen the thread and try again.".into());
    }
    let (folder, session) = {
        #[cfg(desktop)]
        let selected = workspace.as_ref().map(|w| w.folder.clone());
        #[cfg(desktop)]
        let selected_native = selected_native_session;
        #[cfg(desktop)]
        let checkout = checkout.clone();
        let (db, account, conversation, engine, run) = (
            db.clone(),
            facts.account.clone(),
            conversation.clone(),
            engine.clone(),
            run_id.clone(),
        );
        tokio::task::spawn_blocking(move || -> Result<_, String> {
            let folder = match comparison {
                #[cfg(desktop)]
                Some(base) => crate::repository::worktree::comparison_folder(
                    &db, &account, &conversation, &base,
                )?,
                #[cfg(not(desktop))]
                Some(_) => return Err("Worktree comparisons require Misty desktop.".into()),
                #[cfg(desktop)]
                None if checkout.is_some() => checkout.unwrap().create(&db)
                    .map_err(|_| worker_checkout::REJECTED.to_owned())?,
                #[cfg(desktop)]
                None if selected.is_some() => selected.unwrap(),
                #[cfg(desktop)]
                None if requested_workspace_folder.is_some() => requested_workspace_folder.unwrap(),
                None => super::chat_folder::for_run(&db, &account, &conversation, &agent, &run)?,
            };
            let folder_text = folder.to_string_lossy().into_owned();
            let session = if fresh {
                let _ = store::forget_session(&db, &account, &conversation);
                None
            } else if resumed_session.is_some() {
                resumed_session
            } else {
                #[cfg(desktop)]
                if let Some(native) = selected_native {
                    Some(native)
                } else {
                    store::session(&db, &account, &conversation, &engine, &folder_text)
                }
                #[cfg(not(desktop))]
                store::session(&db, &account, &conversation, &engine, &folder_text)
            };
            Ok((folder, session))
        })
        .await
        .map_err(|error| error.to_string())??
    };
    #[cfg(desktop)]
    if let Some(checkout) = checkout.as_ref() {
        checkout.verify(app).await?;
    }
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
    let (images, files) = if private_files {
        super::run_prompt::private_inputs(&body, &run_id, &engine, engine_impl.supports_images())?
    } else {
        (
            save_images(&body["attachments"]),
            save_files(&body["attachments"], &run_id),
        )
    };
    let typed = body["prompt"].as_str().unwrap_or("");
    let prompt = turn_text(typed, &files, &body["engine"]["teammates"]);
    let fresh = session.is_none();
    super::agent_memory::before_turn(app, &run_id, &body, &engine).await;
    let system = system_text([
        agent_note(&body["agent"]),
        kit_note(&body["agent_kit"]),
        Some(work_note(
            crate::artifacts::tools::space_of(&body).is_some(),
            body["thread_prompt_id"].is_string() && !super::chat_folder::is_scratch(&db, &folder),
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
            #[cfg(desktop)]
            workspace_revision: workspace.as_ref().map(|w| w.revision().to_owned()),
            #[cfg(not(desktop))]
            workspace_revision: None,
            #[cfg(desktop)]
            account_epoch,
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
    // A private review uses native CLI approval prompts, without a Misty
    // workspace token or shared project connectors.
    let mut mcp_servers = if isolated {
        None
    } else {
        super::mcp::servers_for(app, &run_id).await
    };
    if !isolated && !limits.hosted {
        add_shared_servers(
            app,
            &mut mcp_servers,
            &engine,
            &body["agent_kit"]["mcp_servers"],
        )
        .await;
    }
    super::mcp::resolve_servers_secrets(&mut mcp_servers).await;
    #[cfg(desktop)]
    if let Some(checkout) = checkout.as_ref() {
        if checkout.verify(app).await.is_err() {
            bridge::fail(&run_id, "The coordinator changed during checkout.");
            return Ok(());
        }
    }
    #[cfg(desktop)]
    if let Some(selected) = workspace.as_ref() {
        if let Err(error) = selected.check(app).await {
            bridge::fail(&run_id, &error);
            return Ok(());
        }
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
    // Include the revision in the warm CLI fingerprint, even after A → B → A.
    #[cfg(desktop)]
    let key = {
        let mut key = key;
        if let Some(selected) = workspace.as_ref() {
            key.push(format!("workspace:{}", selected.revision()));
        }
        if let Some(proxy_fp) = crate::config::proxy::fingerprint() {
            key.push(proxy_fp);
        }
        key
    };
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
            profile_id: pick("profile_id"),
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
            profile_id: pick("profile_id"),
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
        let engine_static = engine::EngineKind::from_id(&engine)
            .map(engine::EngineKind::id)
            .unwrap_or("agy");
        let started = super::acp_core::launch(super::acp_core::Launch {
            engine: engine_static,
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
            profile_id: pick("profile_id"),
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

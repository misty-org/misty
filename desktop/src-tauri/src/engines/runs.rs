use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use misty_agents::engine::attached_files::with_attached_files;
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::agents::run_control::engine_modes;
use crate::agents::run_control::tool_gate;
use crate::agents::run_control::tool_policy::RunFacts;
use crate::app::runtime::MistyRuntime;

use super::bridge;
use super::run_prompt::{history_note, instructions, save_files, save_images, system_text};
use super::{store, support};

#[path = "runs_notes.rs"]
mod notes;
#[path = "worker_checkout.rs"]
mod worker_checkout;
use notes::note;

struct LiveRun {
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
    changed();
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

pub(crate) fn is_live(run_id: &str) -> bool {
    live().get(run_id).is_some_and(|run| !run.parked)
}

/// Whether an agent is working, in its turn or on what it left running after it.
pub(crate) fn any_working() -> bool {
    live().values().any(|run| !run.warm)
}

/// Says that a run started, paused or ended. Never called with the runs locked.
fn changed() {
    if let Some(app) = APP.get() {
        crate::agents::keep_awake::runs_changed(app);
    }
}

pub(crate) fn has_live_turn(account: &str, conversation: &str) -> bool {
    if conversation.is_empty() {
        return false;
    }
    let active_in_runs = live()
        .values()
        .any(|run| !run.parked && run.account == account && run.conversation == conversation);
    active_in_runs || super::live_runs::has_live_turn(account, conversation)
}

/// Whether a turn works in this conversation that isn't one of those named with `prefix`.
pub(crate) fn has_other_live_turn(account: &str, conversation: &str, prefix: &str) -> bool {
    live().iter().any(|(run_id, run)| {
        !run.parked
            && !run_id.starts_with(prefix)
            && run.account == account
            && run.conversation == conversation
    })
}

fn stopped(run_id: &str) {
    STOPPED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(run_id.to_string());
    crate::files::agent_ask::run_over(run_id);
}

pub(crate) fn cancel(run_id: &str) -> bool {
    cancel_inner(run_id, true)
}

pub(crate) fn cancel_from_host(run_id: &str) -> bool {
    cancel_inner(run_id, false)
}

fn cancel_inner(run_id: &str, notify_host: bool) -> bool {
    let state = live().get(run_id).map(|run| (run.parked, run.warm));
    match state {
        Some((false, _)) => {
            stopped(run_id);
            if !super::live_runs::stop(run_id) {
                bridge::cancel(run_id);
            }
            if notify_host {
                super::agent_host::end(run_id, true);
            }
            true
        }
        Some((true, false)) => {
            stopped(run_id);
            if notify_host {
                super::agent_host::end(run_id, true);
            }
            super::live_runs::end(run_id);
            true
        }
        Some((true, true)) | None => {
            if super::agent_host::is_open(run_id) {
                stopped(run_id);
                if notify_host {
                    super::agent_host::end(run_id, true);
                }
                return true;
            }
            if notify_host {
                super::agent_host::end(run_id, true);
            }
            false
        }
    }
}

pub(crate) fn live_run_ids_for_bot(account: &str, bot_id: &str) -> Vec<String> {
    live()
        .iter()
        .filter(|(_, run)| {
            !run.parked
                && run.account == account
                && (run.body["bot_id"].as_str() == Some(bot_id)
                    || run.body["agent_id"].as_str() == Some(bot_id))
        })
        .map(|(id, _)| id.clone())
        .collect()
}

pub fn stop_all() {
    let runs: Vec<String> = live()
        .iter()
        .filter(|(_, run)| !run.warm)
        .map(|(id, _)| id.clone())
        .collect();
    for run in runs {
        cancel(&run);
    }
    super::live_runs::close_all();
}

/// Ends what runs for an agent. Its engine keeps the folders it was opened with, so only this takes
/// one away from it before the next message.
pub(crate) fn stop_agent(agent: &str) {
    end_where(|run| run.body["agent_id"].as_str() == Some(agent));
}

/// Ends what runs in a folder, or inside it, for one account.
pub(crate) fn stop_in(account: &str, folder: &Path) {
    end_where(|run| run.account == account && store::within(Path::new(&run.folder), folder));
}

fn end_where(ends: impl Fn(&LiveRun) -> bool) {
    let runs: Vec<(String, bool, bool)> = live()
        .iter()
        .filter(|(_, run)| ends(run))
        .map(|(id, run)| (id.clone(), run.parked, run.warm))
        .collect();
    for (run, parked, warm) in runs {
        if !parked {
            stopped(&run);
            bridge::cancel(&run);
        } else if !warm {
            stopped(&run);
        }
        if !warm {
            super::agent_host::end(&run, true);
        }
        super::live_runs::end(&run);
    }
}

/// What the run's agent is told for the whole chat.
pub(super) fn instructions_of(run_id: &str, body: &Value) -> String {
    let (Some(app), Some(folder)) = (app(), folder_of(run_id)) else {
        return String::new();
    };
    let db = app.state::<MistyRuntime>().environment.store();
    instructions(body, !super::chat_folder::is_scratch(&db, &folder)).unwrap_or_default()
}

pub fn stop_parked() {
    super::live_runs::close_all();
}

pub fn stop_idle() {
    super::live_runs::close_idle();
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
    }
    started
}

async fn launch(
    app: &AppHandle,
    run_id: String,
    mut body: Value,
    _caller: Option<&str>,
) -> Result<(), String> {
    if let Some(parent_id) = body["parent_run_id"]
        .as_str()
        .or_else(|| body["delegated_from"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
    {
        if let Some(parent_body) = request_of(&parent_id) {
            if body["toolsWindowLabel"]
                .as_str()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
            {
                if let Some(label) = parent_body["toolsWindowLabel"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        parent_body["window_label"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                    })
                {
                    body["toolsWindowLabel"] = Value::String(label.to_owned());
                    if body["window_label"]
                        .as_str()
                        .map(str::trim)
                        .unwrap_or("")
                        .is_empty()
                    {
                        body["window_label"] = Value::String(label.to_owned());
                    }
                }
            }
            if body.get("browser").is_none() {
                if let Some(parent_browser) = parent_body["browser"].as_bool() {
                    body["browser"] = Value::Bool(parent_browser);
                }
            } else if parent_body["browser"].as_bool() == Some(false) {
                body["browser"] = Value::Bool(false);
            }
        }
    }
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
    let checkout = if body.get("worker_worktree").is_some() {
        let checked = crate::config::engine_channels::ensure_enabled(&engine)
            .and_then(|_| worker_checkout::authorized(&run_id, &body, &engine, app));
        let checkout = checked.map_err(|_| worker_checkout::REJECTED.to_owned())?;
        checkout.verify()?;
        Some(checkout)
    } else {
        None
    };
    let fresh = body["engine"]["fresh"].as_bool() == Some(true)
        || body.get("fresh").and_then(Value::as_bool) == Some(true);
    if fresh && !conversation.is_empty() {
        super::live_runs::close_conversation(&facts.account, &conversation);
    }
    let resumed_session = body["engine"]["session_id"]
        .as_str()
        .filter(|id| !id.is_empty() && body["resumed_from"].is_string())
        .map(str::to_owned);
    let requested_workspace_folder = if checkout.is_none() {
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
    let (folder, session, resume_override, rollback_before_turn) = {
        let checkout = checkout.clone();
        let (db, account, conversation, engine, run) = (
            db.clone(),
            facts.account.clone(),
            conversation.clone(),
            engine.clone(),
            run_id.clone(),
        );
        tokio::task::spawn_blocking(move || -> Result<_, String> {
            let chosen = match checkout {
                Some(checkout) => Some(
                    checkout
                        .create(&db)
                        .map_err(|_| worker_checkout::REJECTED.to_owned())?,
                ),
                None => requested_workspace_folder,
            };
            let folder = match chosen {
                Some(folder) => folder,
                None => super::chat_folder::for_run(&db, &account, &conversation, "", &run)?,
            };
            let folder_text = folder.to_string_lossy().into_owned();
            let (session, resume_override, rollback_before_turn) = if fresh {
                let _ = store::forget_session(&db, &account, &conversation);
                super::thread_turns::clear_pending_resume(&db, &conversation);
                (None, None, None)
            } else if resumed_session.is_some() {
                (resumed_session, None, None)
            } else if let Some(pending) = super::thread_turns::peek_pending_resume(
                &db,
                &account,
                &conversation,
                &engine,
                &folder_text,
            ) {
                (
                    Some(pending.session.session_id.clone()),
                    Some(pending.session),
                    pending.rollback_before_turn,
                )
            } else {
                (
                    store::session(&db, &account, &conversation, &engine, &folder_text),
                    None,
                    None,
                )
            };
            Ok((folder, session, resume_override, rollback_before_turn))
        })
        .await
        .map_err(|error| error.to_string())??
    };
    if let Some(checkout) = checkout.as_ref() {
        checkout.verify()?;
    }
    let folder_text = folder.to_string_lossy().into_owned();
    if !misty_core::files::fs::is_dir(&folder) {
        return Err("This chat's folder is gone.".into());
    }
    let engine_impl = super::engine_by_id(&engine).ok_or("That engine has no adapter.")?;
    let permission = engine_modes::launch_for(engine_impl.as_ref(), &body)?;
    let pick = |name: &str| {
        body["engine"][name]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    let images = save_images(&body["attachments"]);
    let files = save_files(&body["attachments"], &run_id);
    let typed = body["prompt"].as_str().unwrap_or("");
    let prompt = with_attached_files(typed.to_string(), &files);
    let fresh = session.is_none();
    // Memory goes in front of the first message as marked reference data, never into the instructions, and stays the
    // same for the whole chat. An agent working for another one gets what it needs from that one.
    let starts_with_memory = fresh
        && facts.parent_run_id.is_empty()
        && !facts.is_bot
        && !typed.trim_start().starts_with('/');
    let memory = if starts_with_memory {
        // Memory is looked up by the person's own words, never by what Buddy read on their screen.
        let asked = body["said"].as_str().unwrap_or(typed);
        super::memory_tools::start(app, &facts, asked).await
    } else {
        None
    };
    // The agent's own notes for the project, which it reads and writes itself. A chat without a project has none, and
    // an agent working for another one leaves them to that one.
    let notes = (facts.parent_run_id.is_empty() && !facts.is_bot)
        .then(|| misty_agents::recall::workspace::kept_by_misty(&engine, &folder))
        .flatten()
        .filter(|notes| misty_agents::engine::memory_folder::make(notes).is_ok());
    let prompt = match &notes {
        Some(notes) if starts_with_memory => {
            format!(
                "{}\n\n{prompt}",
                misty_agents::engine::memory_folder::start(notes)
            )
        }
        _ => prompt,
    };
    let mut kept_body = body.clone();
    kept_body[super::agent_host::MEMORY_FROM] = Value::Null;
    let prompt = match memory {
        Some((memory, from)) => {
            kept_body[super::agent_host::MEMORY_FROM] = from;
            format!("{memory}\n\n{prompt}")
        }
        None => prompt,
    };
    // Every message says where the person is now, since they move about between messages.
    kept_body["on_page"] = Value::Null;
    let on_page = if facts.parent_run_id.is_empty() && !typed.trim_start().starts_with('/') {
        super::on_page::read(&body["on_page"])
    } else {
        None
    };
    let prompt = match on_page {
        Some(page) => {
            tool_gate::note_on_page(app, &facts, &page.site).await;
            format!("{}\n\n{prompt}", page.text)
        }
        None => prompt,
    };
    let requested_extension_ids: Option<Vec<String>> = body
        .get("enabled_extension_ids")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect()
        });
    let enabled_hub_skills = if !facts.is_bot {
        super::extension_repos::resolve_enabled_skills(
            &db,
            &facts.account,
            &engine,
            requested_extension_ids.as_deref(),
        )
    } else {
        Vec::new()
    };
    let prompt =
        match super::extension_repos::format_invoked_skills_prompt(&enabled_hub_skills, typed) {
            Some(active) => format!("{active}\n\n{prompt}"),
            None => prompt,
        };
    let hub_skills_note =
        super::extension_repos::format_skills_system_note(&enabled_hub_skills, &engine);
    let hub_skills_key = (!enabled_hub_skills.is_empty()).then(|| {
        let joined: Vec<&str> = enabled_hub_skills.iter().map(|s| s.id.as_str()).collect();
        format!(
            "skills:{}",
            blake3::hash(joined.join("\n").as_bytes()).to_hex()
        )
    });
    let system = system_text([
        instructions(&body, !super::chat_folder::is_scratch(&db, &folder)),
        crate::agents::model_guide::load_merged_guide_for_folder(
            &db,
            &facts.account,
            Some(&folder),
        ),
        hub_skills_note,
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
            account_epoch,
            body: kept_body,
            engine: engine.clone(),
            account: facts.account.clone(),
            conversation: conversation.clone(),
            folder: folder_text.clone(),
            images: images.clone(),
            parked: false,
            warm: false,
        },
    );
    changed();
    let kind = super::live_runs::kind_of(&engine);
    bridge::open(&run_id, kind.is_some());
    super::agent_host::begin(&run_id);
    if facts.parent_run_id.is_empty() && !conversation_text.is_empty() {
        super::thread_turns::begin(app, &run_id, &facts.account, &conversation_text, &folder).await;
    }
    let mut mcp_servers = super::agent_host::mcp_servers_for(&run_id).await;
    if !facts.is_bot {
        let repo_mcps = super::extension_repos::resolve_enabled_repo_mcps(
            &db,
            &facts.account,
            &engine,
            requested_extension_ids.as_deref(),
        );
        if !repo_mcps.is_empty() {
            let map = mcp_servers
                .get_or_insert_with(|| Value::Object(serde_json::Map::new()))
                .as_object_mut();
            if let Some(map) = map {
                for (name, server) in repo_mcps {
                    if name != "misty" && !map.contains_key(&name) {
                        map.insert(name, server);
                    }
                }
            }
        }
    }
    if !facts.is_bot {
        super::mcp_manage::apply_run_mcp_config(&db, &facts.account, &engine, &mut mcp_servers)
            .await;
    }
    super::skills_secrets::resolve_servers_secrets(&mut mcp_servers).await;
    if let Some(checkout) = checkout.as_ref() {
        if checkout.verify().is_err() {
            bridge::fail(&run_id, "The coordinator changed during checkout.");
            return Ok(());
        }
    }
    let key: Vec<String> = ["browser", "buddy"]
        .into_iter()
        .filter(|flag| body[*flag].as_bool() == Some(true))
        .map(str::to_string)
        .chain(hub_skills_key)
        .collect();
    let key = key
        .into_iter()
        .chain(crate::config::proxy::fingerprint())
        .collect();
    let Some(kind) = kind else {
        bridge::fail(&run_id, "That engine has no adapter.");
        return Ok(());
    };
    let started = super::live_runs::launch(super::live_runs::Launch {
        kind,
        run_id: run_id.clone(),
        account: facts.account.clone(),
        conversation: conversation_text.clone(),
        folder: folder_text,
        notes,
        session,
        resume_override,
        rollback_before_turn,
        prompt,
        images: images
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect(),
        model: pick("model"),
        effort: pick("effort"),
        profile_id: pick("profile_id").or_else(|| {
            super::account_profiles::chat_profile(&facts.account, &conversation_text, &engine)
        }),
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
    Ok(())
}

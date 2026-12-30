//! The runs the app knows, and how one is asked for. A message becomes a ticket for `misty-agents` at once (`submit`),
//! and what its agent needs is made when the ticket's turn has come (`prepare`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use misty_agents::engine::attached_files::with_attached_files;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::agents::run_control::engine_modes;
use crate::agents::run_control::tool_gate;
use crate::agents::run_control::tool_policy::RunFacts;
use crate::app::runtime::MistyRuntime;

use super::agent_host::{facts_of, run_of, MEMORY_FROM};
use super::run_prompt::{history_note, instructions, save_files, save_images, system_text};
use super::tickets::{self, Ticket};
use super::{bridge, store, support, ticket_start};

#[path = "runs_notes.rs"]
mod notes;
#[path = "worker_checkout.rs"]
mod worker_checkout;
use notes::note;

/// Shortest and longest wait for a usage limit to reset.
const MIN_LIMIT_WAIT_MS: u64 = 60 * 1000;
const MAX_LIMIT_WAIT_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const STOP_ALL_WAIT: std::time::Duration = std::time::Duration::from_secs(4);

struct LiveRun {
    account_epoch: u64,
    body: Value,
    account: String,
    conversation: String,
    folder: String,
    images: Vec<PathBuf>,
    /// Where the person was when they sent it. It is private and never saved, so it is only here.
    on_page: Value,
    /// It waits in the queue.
    queued: bool,
    /// Its start was made by this app.
    prepared: bool,
    parked: bool,
    warm: bool,
}

impl LiveRun {
    fn new(body: Value, account: &str, folder: &str) -> Self {
        Self {
            account_epoch: crate::browser::profiles::account_epoch(),
            conversation: body["conversation_id"].as_str().unwrap_or("").to_owned(),
            body,
            account: account.to_owned(),
            folder: folder.to_owned(),
            images: Vec::new(),
            on_page: Value::Null,
            queued: false,
            prepared: false,
            parked: false,
            warm: false,
        }
    }

    fn works(&self) -> bool {
        !self.parked && !self.queued
    }
}

static LIVE: LazyLock<Mutex<HashMap<String, LiveRun>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static STOPPED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

fn live() -> std::sync::MutexGuard<'static, HashMap<String, LiveRun>> {
    LIVE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn request_of(run_id: &str) -> Option<Value> {
    live().get(run_id).map(|run| run.body.clone())
}

pub(crate) fn folder_of(run_id: &str) -> Option<PathBuf> {
    live().get(run_id).map(|run| PathBuf::from(&run.folder))
}

pub(super) fn is_known(run_id: &str) -> bool {
    live().contains_key(run_id)
}

pub(super) fn known() -> Vec<String> {
    live().keys().cloned().collect()
}

pub(super) fn pictures() -> Vec<PathBuf> {
    live().values().flat_map(|run| run.images.clone()).collect()
}

/// Another run reads the pictures of this one, so they stay until Misty starts again.
pub(super) fn leave_pictures(run_id: &str) {
    if let Some(run) = live().get_mut(run_id) {
        run.images.clear();
    }
}

pub(super) fn was_prepared(run_id: &str) -> bool {
    live().get(run_id).is_some_and(|run| run.prepared)
}

/// Takes in a run that this app didn't start.
pub(super) fn adopt(ticket: &Ticket, request: Value) {
    let body = if request.is_object() {
        request
    } else {
        json!({
            "account": ticket.account,
            "conversation_id": ticket.thread,
            "prompt": ticket.work.text,
            "engine": { "id": ticket.engine },
        })
    };
    crate::agents::run_control::local_runs::note_account(&ticket.id, &ticket.account);
    if let Some(app) = APP.get() {
        crate::agents::run_control::run_ledger::note_start(app, &ticket.id, &body);
    }
    live()
        .entry(ticket.id.clone())
        .or_insert_with(|| LiveRun::new(body, &ticket.account, &ticket.folder));
    changed();
}

pub(super) fn set_queued(run_id: &str, queued: bool) {
    let differs = live()
        .get_mut(run_id)
        .is_some_and(|run| std::mem::replace(&mut run.queued, queued) != queued);
    if differs {
        changed();
    }
}

/// A message was taken out of the queue, so its run never happens.
pub(super) fn forget(run_id: &str) {
    note(run_id, bridge::RunNote::Ended);
}

pub(crate) fn wants(body: &Value) -> bool {
    body["engine"]["id"].as_str().is_some_and(super::is_engine)
}

/// Whether the run waits or works.
pub(crate) fn is_live(run_id: &str) -> bool {
    live().get(run_id).is_some_and(|run| !run.parked)
}

/// Whether an agent is working, in its turn or on what it left running after it.
pub(crate) fn any_working() -> bool {
    live().values().any(|run| !run.warm && !run.queued)
}

/// Says that a run started, paused or ended. Never called with the runs locked.
fn changed() {
    if let Some(app) = APP.get() {
        crate::agents::keep_awake::runs_changed(app);
    }
}

pub(crate) fn has_live_turn(account: &str, conversation: &str) -> bool {
    !conversation.is_empty()
        && live()
            .values()
            .any(|run| run.works() && run.account == account && run.conversation == conversation)
}

/// Whether a turn works in this conversation that isn't one of those named with `prefix`.
pub(crate) fn has_other_live_turn(account: &str, conversation: &str, prefix: &str) -> bool {
    live().iter().any(|(run_id, run)| {
        run.works()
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

/// Stops a run, wherever it is. The agents it started stop with it.
pub(crate) fn cancel(run_id: &str) -> bool {
    let has_work = live().get(run_id).is_some_and(|run| !run.warm);
    if has_work {
        stopped(run_id);
    }
    tickets::stop(run_id);
    has_work
}

pub(crate) fn live_run_ids_for_bot(account: &str, bot_id: &str) -> Vec<String> {
    live()
        .iter()
        .filter(|(_, run)| {
            run.works()
                && run.account == account
                && (run.body["bot_id"].as_str() == Some(bot_id)
                    || run.body["agent_id"].as_str() == Some(bot_id))
        })
        .map(|(id, _)| id.clone())
        .collect()
}

/// Stops everything because the person quits. What waits stays in the queue, on hold.
pub(super) async fn stop_all() {
    let (waiting, working): (Vec<_>, Vec<_>) = live()
        .iter()
        .filter(|(_, run)| !run.warm)
        .map(|(id, run)| (id.clone(), run.conversation.clone(), run.queued))
        .partition(|(_, _, queued)| *queued);
    let threads: HashSet<String> = waiting.into_iter().map(|(_, thread, _)| thread).collect();
    let stops = async {
        for thread in threads {
            let _ = tickets::ask(json!({ "ask": "hold", "thread": thread, "held": true })).await;
        }
        futures_util::future::join_all(working.iter().map(|(run, _, _)| {
            stopped(run);
            tickets::ask(json!({ "ask": "stop", "id": run }))
        }))
        .await;
        tickets::rest(None).await;
    };
    let _ = tokio::time::timeout(STOP_ALL_WAIT, stops).await;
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
    let runs: Vec<(String, String, bool)> = live()
        .iter()
        .filter(|(_, run)| ends(run))
        .map(|(id, run)| (id.clone(), run.conversation.clone(), run.warm))
        .collect();
    for (run, thread, warm) in runs {
        if warm {
            tickets::rest_later(Some(thread));
        } else {
            cancel(&run);
        }
    }
}

pub fn stop_idle() {
    tickets::rest_later(None);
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

fn word<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().map(str::trim).unwrap_or("")
}

/// An agent that another one started shows its pages in the same window, and has no browser when that one has none.
fn like_its_parent(body: &mut Value) {
    let parent = [word(body, "parent_run_id"), word(body, "delegated_from")]
        .into_iter()
        .find(|id| !id.is_empty())
        .map(str::to_owned);
    let Some(parent) = parent.as_deref().and_then(request_of) else {
        return;
    };
    if word(body, "toolsWindowLabel").is_empty() {
        let label = [
            word(&parent, "toolsWindowLabel"),
            word(&parent, "window_label"),
        ]
        .into_iter()
        .find(|label| !label.is_empty());
        if let Some(label) = label {
            body["toolsWindowLabel"] = json!(label);
            if word(body, "window_label").is_empty() {
                body["window_label"] = json!(label);
            }
        }
    }
    match parent["browser"].as_bool() {
        Some(browser) if body.get("browser").is_none() || !browser => {
            body["browser"] = json!(browser);
        }
        _ => {}
    }
}

fn is_fresh(body: &Value) -> bool {
    body["engine"]["fresh"].as_bool() == Some(true) || body["fresh"].as_bool() == Some(true)
}

/// The paths of the files that came with a message, the pictures apart.
fn attached(body: &Value) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut images, mut files) = (Vec::new(), Vec::new());
    for file in body["attachments"].as_array().into_iter().flatten() {
        let Some(path) = file["path"].as_str() else {
            continue;
        };
        if word(file, "mime_type").starts_with("image/") {
            images.push(PathBuf::from(path));
        } else {
            files.push(PathBuf::from(path));
        }
    }
    (images, files)
}

fn kept_files(images: &[PathBuf], files: &[PathBuf]) -> Value {
    let kept = |path: &PathBuf, mime: String| {
        json!({
            "name": path.file_name().map(|name| name.to_string_lossy()),
            "mime_type": mime,
            "path": path,
        })
    };
    let picture = |path: &PathBuf| {
        let ending = path.extension().and_then(|ending| ending.to_str());
        match ending.unwrap_or("png") {
            "jpg" => "image/jpeg".to_owned(),
            ending => format!("image/{ending}"),
        }
    };
    images
        .iter()
        .map(|path| kept(path, picture(path)))
        .chain(files.iter().map(|path| kept(path, String::new())))
        .collect()
}

pub(crate) async fn start(app: &AppHandle, run_id: String, body: Value) -> Result<(), String> {
    start_from(app, run_id, body, None).await
}

/// Puts a message in the queue of this computer. It is saved there when this returns.
pub(crate) async fn start_from(
    app: &AppHandle,
    run_id: String,
    body: Value,
    caller: Option<&str>,
) -> Result<(), String> {
    let submitted = submit(app, &run_id, body, caller).await;
    if submitted.is_err() {
        forget(&run_id);
    }
    submitted
}

async fn submit(
    app: &AppHandle,
    run_id: &str,
    mut body: Value,
    caller: Option<&str>,
) -> Result<(), String> {
    like_its_parent(&mut body);
    let engine = body["engine"]["id"]
        .as_str()
        .filter(|id| super::is_engine(id) && ticket_start::kind_of(id).is_some())
        .ok_or("That engine has no adapter.")?
        .to_owned();
    support::state().ok_or_else(super::not_ready)?;
    let engine_impl = super::engine_by_id(&engine).ok_or("That engine has no adapter.")?;
    engine_modes::launch_for(engine_impl.as_ref(), &body)?;
    let facts = facts_of(run_id, &body, crate::host::signed_account);
    let db = app.state::<MistyRuntime>().environment.store();
    let conversation = word(&body, "conversation_id").to_owned();
    if conversation.starts_with("worker_") {
        return Err("Worker checkouts must start from a coordinator.".into());
    }
    let wants_checkout = body.get("worker_worktree").is_some();
    if (body.get("worker_repo").is_some() || body.get("worker_base_branch").is_some())
        && !wants_checkout
    {
        return Err("A worker repository needs a detached checkout.".into());
    }
    let checkout = if wants_checkout {
        let checked = crate::config::engine_channels::ensure_enabled(&engine)
            .and_then(|_| worker_checkout::authorized(run_id, &body, &engine, app));
        let checkout = checked.map_err(|_| worker_checkout::REJECTED.to_owned())?;
        checkout.verify()?;
        Some(checkout)
    } else {
        None
    };
    let requested = word(&body, "workspace_folder").to_owned();
    let linked = if checkout.is_none() && !requested.is_empty() {
        let webview = caller
            .and_then(|label| app.get_webview(label))
            .ok_or("That workspace is no longer linked to this window.")?;
        Some(crate::project::workspace_folder(&webview, &facts.account, &requested).await?)
    } else {
        None
    };
    let folder = {
        let (db, account, conversation, run, checkout) = (
            db.clone(),
            facts.account.clone(),
            conversation.clone(),
            run_id.to_owned(),
            checkout.clone(),
        );
        tokio::task::spawn_blocking(move || match (checkout, linked) {
            (Some(checkout), _) => checkout
                .create(&db)
                .map_err(|_| worker_checkout::REJECTED.to_owned()),
            (None, Some(folder)) => Ok(folder),
            (None, None) => super::chat_folder::for_run(&db, &account, &conversation, "", &run),
        })
        .await
        .map_err(|error| error.to_string())??
    };
    if let Some(checkout) = checkout.as_ref() {
        checkout.verify()?;
    }
    if !misty_core::files::fs::is_dir(&folder) {
        return Err("This chat's folder is gone.".into());
    }
    let folder_text = folder.to_string_lossy().into_owned();

    let images = save_images(&body["attachments"]);
    let files = save_files(&body["attachments"], run_id);
    body["attachments"] = kept_files(&images, &files);
    let mut part = |name: &str| {
        body.as_object_mut()
            .and_then(|body| body.remove(name))
            .unwrap_or_default()
    };
    let (on_page, queue, shown_files) = (part("on_page"), part("queue"), part("shown_files"));
    let prompt = body["prompt"].as_str().unwrap_or("").to_owned();
    let shown = [word(&body, "shown"), word(&body, "said")]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or(&prompt)
        .to_owned();
    let run = run_of(
        &facts,
        &body,
        Some(folder.clone()),
        instructions(&body, !super::chat_folder::is_scratch(&db, &folder)).unwrap_or_default(),
    );
    let mut known = LiveRun::new(body.clone(), &facts.account, &folder_text);
    known.queued = true;
    known.on_page = on_page;
    known.images.clone_from(&images);
    live().insert(run_id.to_owned(), known);
    let pictures: Vec<Value> = images
        .iter()
        .map(|path| json!({ "name": path.file_name().map(|name| name.to_string_lossy()), "path": path }))
        .collect();
    // A run without a conversation has a thread of its own, which nobody sees in a list.
    let thread = if conversation.is_empty() {
        run_id
    } else {
        &conversation
    };
    tickets::ask(json!({
        "ask": "submit",
        "id": run_id,
        "account": facts.account,
        "thread": thread,
        "engine": engine,
        "folder": folder_text,
        "shown": shown,
        "text": with_attached_files(prompt, &files),
        "attachments": pictures,
        "files": shown_files,
        "run": run,
        "request": body,
        "needs": queue["needs"].as_array().cloned().unwrap_or_default(),
        "inFront": queue["inFront"].as_bool() == Some(true),
        "held": queue["held"].as_bool() == Some(true),
    }))
    .await
    .map(drop)
}

/// What the host keeps when the person changes how a thread's agent works.
pub(super) fn settings_of(thread: &str, request: Value) -> Result<Value, String> {
    let engine = word(&request["engine"], "id");
    if thread.is_empty() || !super::is_engine(engine) {
        return Err("That engine has no adapter.".into());
    }
    let mut request = request;
    if let Some(request) = request.as_object_mut() {
        for part in [
            "on_page",
            "queue",
            "shown_files",
            "turn_settings",
            "attachments",
        ] {
            request.remove(part);
        }
    }
    let facts = facts_of("", &request, crate::host::signed_account);
    let told = instructions(&request, !word(&request, "workspace_folder").is_empty());
    let run = run_of(&facts, &request, None, told.unwrap_or_default());
    Ok(json!({ "ask": "settings", "thread": thread, "run": run, "request": request }))
}

/// What a message that still waits says from now on. Its files stay.
pub(super) async fn change_of(id: &str, text: &str) -> Result<Value, String> {
    let kept = tickets::ask(json!({ "ask": "turn", "id": id })).await?;
    let mut request = kept["request"].clone();
    if request.is_object() {
        request["prompt"] = json!(text);
        if let Some(run) = live().get_mut(id) {
            run.body["prompt"] = json!(text);
        }
    }
    let (_, files) = attached(&request);
    Ok(json!({
        "ask": "change",
        "id": id,
        "shown": text,
        "text": with_attached_files(text.to_owned(), &files),
        "request": request,
    }))
}

fn after_limit(ticket: &Ticket, body: &Value) -> Option<Value> {
    let engine = &body["engine"];
    // One that goes on after a limit doesn't do so a second time.
    if engine["resume_after_limit"].as_bool() != Some(true) || ticket.started_by == "limit_reset" {
        return None;
    }
    let wait = engine["max_resume_wait_ms"]
        .as_u64()
        .filter(|wait| *wait > 0)
        .map_or(MAX_LIMIT_WAIT_MS, |wait| {
            wait.clamp(MIN_LIMIT_WAIT_MS, MAX_LIMIT_WAIT_MS)
        });
    Some(json!({
        "longestWaitMs": wait,
        "text": word(engine, "resume_after_limit_prompt"),
    }))
}

/// The servers of the person's own that the agent may use. Misty's own tools come from the host.
async fn own_servers(
    db: &misty_core::storage::store::Store,
    facts: &RunFacts,
    engine: &str,
    extensions: Option<&[String]>,
) -> Option<Value> {
    let mut servers: Option<Value> = None;
    if !facts.is_bot {
        let of_extensions: serde_json::Map<String, Value> =
            super::extension_repos::resolve_enabled_repo_mcps(
                db,
                &facts.account,
                engine,
                extensions,
            )
            .into_iter()
            .filter(|(name, _)| name != "misty")
            .collect();
        if !of_extensions.is_empty() {
            servers = Some(Value::Object(of_extensions));
        }
        super::mcp_manage::apply_run_mcp_config(db, &facts.account, engine, &mut servers).await;
    }
    super::skills_secrets::resolve_servers_secrets(&mut servers).await;
    servers
}

/// Makes a ticket's start: the agent's program with the person's own settings, and what its message needs with it.
pub(super) async fn prepare(
    app: &AppHandle,
    ticket: &Ticket,
    body: Value,
) -> Result<Value, String> {
    let kind = ticket_start::kind_of(&ticket.engine).ok_or("That engine has no adapter.")?;
    let engine = ticket.engine.as_str();
    let engine_impl = super::engine_by_id(engine).ok_or("That engine has no adapter.")?;
    support::state().ok_or_else(super::not_ready)?;
    let permission = engine_modes::launch_for(engine_impl.as_ref(), &body)?.to_string();
    let mut facts = RunFacts::of_request(&ticket.id, &body);
    facts.account.clone_from(&ticket.account);
    let conversation = word(&body, "conversation_id").to_owned();
    let folder = PathBuf::from(&ticket.folder);
    if !misty_core::files::fs::is_dir(&folder) {
        return Err("This chat's folder is gone.".into());
    }
    let db = app.state::<MistyRuntime>().environment.store();
    crate::agents::run_control::local_runs::note_account(&ticket.id, &ticket.account);
    crate::agents::run_control::run_ledger::note_start(app, &ticket.id, &body);
    crate::agents::run_control::turn_rewind::before_run(app, &ticket.id, &body).await;

    let (images, files) = attached(&body);
    let on_page = {
        let mut all = live();
        let run = all
            .entry(ticket.id.clone())
            .or_insert_with(|| LiveRun::new(Value::Null, &ticket.account, &ticket.folder));
        run.body = body.clone();
        run.conversation.clone_from(&conversation);
        run.images.clone_from(&images);
        run.queued = false;
        run.prepared = true;
        run.on_page.clone()
    };
    changed();
    let is_own = facts.parent_run_id.is_empty();
    if is_own && !conversation.is_empty() {
        super::thread_turns::begin(app, &ticket.id, &facts.account, &conversation, &folder).await;
    }

    let fresh = is_fresh(&body);
    let (pending, has_session) = {
        let (db, account, conversation, engine, folder) = (
            db.clone(),
            facts.account.clone(),
            conversation.clone(),
            engine.to_owned(),
            ticket.folder.clone(),
        );
        tokio::task::spawn_blocking(move || {
            if fresh {
                super::thread_turns::clear_pending_resume(&db, &conversation);
                return (None, false);
            }
            let pending = super::thread_turns::peek_pending_resume(
                &db,
                &account,
                &conversation,
                &engine,
                &folder,
            );
            let has_session = pending.is_some()
                || store::session(&db, &account, &conversation, &engine, &folder).is_some();
            (pending, has_session)
        })
        .await
        .map_err(|error| error.to_string())?
    };

    let typed = body["prompt"].as_str().unwrap_or("");
    let is_command = typed.trim_start().starts_with('/');
    // Memory goes in front of the first message as marked reference data, never into the instructions, and stays the
    // same for the whole chat. An agent working for another one gets what it needs from that one.
    let starts_with_memory = !has_session && is_own && !facts.is_bot && !is_command;
    let mut first: Vec<String> = Vec::new();
    let mut of_run = body.clone();
    of_run[MEMORY_FROM] = Value::Null;
    if starts_with_memory {
        // Memory is looked up by the person's own words, never by what Buddy read on their screen.
        let asked = body["said"].as_str().unwrap_or(typed);
        if let Some((memory, from)) = super::memory_tools::start(app, &facts, asked).await {
            of_run[MEMORY_FROM] = from;
            first.push(memory);
        }
    }
    // The agent's own notes for the project, which it reads and writes itself. A chat without a project has none, and
    // an agent working for another one leaves them to that one.
    let notes = (is_own && !facts.is_bot)
        .then(|| misty_agents::recall::workspace::kept_by_misty(engine, &folder))
        .flatten()
        .filter(|notes| misty_agents::engine::memory_folder::make(notes).is_ok());
    if let Some(notes) = notes.as_ref().filter(|_| starts_with_memory) {
        first.push(misty_agents::engine::memory_folder::start(notes));
    }

    let mut prompt = with_attached_files(typed.to_owned(), &files);
    // Every message says where the person is now, since they move about between messages.
    if is_own && !is_command {
        if let Some(page) = super::on_page::read(&on_page) {
            tool_gate::note_on_page(app, &facts, &page.site).await;
            prompt = format!("{}\n\n{prompt}", page.text);
        }
    }
    let extensions: Option<Vec<String>> = body["enabled_extension_ids"].as_array().map(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .collect()
    });
    let hub_skills = if facts.is_bot {
        Vec::new()
    } else {
        super::extension_repos::resolve_enabled_skills(
            &db,
            &facts.account,
            engine,
            extensions.as_deref(),
        )
    };
    if let Some(named) = super::extension_repos::format_invoked_skills_prompt(&hub_skills, typed) {
        prompt = format!("{named}\n\n{prompt}");
    }
    let skills_key = (!hub_skills.is_empty()).then(|| {
        let ids: Vec<&str> = hub_skills.iter().map(|skill| skill.id.as_str()).collect();
        format!(
            "skills:{}",
            blake3::hash(ids.join("\n").as_bytes()).to_hex()
        )
    });
    let told = instructions(&body, !super::chat_folder::is_scratch(&db, &folder));
    let system = system_text([
        told.clone(),
        crate::agents::model_guide::load_merged_guide_for_folder(
            &db,
            &facts.account,
            Some(&folder),
        ),
        super::extension_repos::format_skills_system_note(&hub_skills, engine),
    ]);
    let pick = |name: &str| {
        Some(word(&body["engine"], name))
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let key = ["browser", "buddy"]
        .into_iter()
        .filter(|flag| body[*flag].as_bool() == Some(true))
        .map(str::to_owned)
        .chain(skills_key)
        .chain(crate::config::proxy::fingerprint())
        .collect();
    let (resume, rollback_before_turn) = pending
        .map(|pending| (Some(pending.session), pending.rollback_before_turn))
        .unwrap_or_default();
    let launch = ticket_start::Launch {
        kind,
        run_id: ticket.id.clone(),
        account: facts.account.clone(),
        thread: ticket.thread.clone(),
        folder: ticket.folder.clone(),
        notes,
        resume,
        rollback_before_turn,
        prompt,
        images: images
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect(),
        model: pick("model"),
        effort: pick("effort"),
        profile_id: pick("profile_id").or_else(|| {
            super::account_profiles::chat_profile(&facts.account, &conversation, engine)
        }),
        permission,
        sandboxed: engine_impl.folder_sandbox(),
        mcp_servers: own_servers(&db, &facts, engine, extensions.as_deref()).await,
        system,
        key,
        caps: serde_json::from_value(body["engine"]["caps"].clone()).unwrap_or_default(),
    };
    let start = ticket_start::start(&launch).await?;
    tickets::keep_staged(ticket, start.staged);
    let run = run_of(&facts, &of_run, Some(folder), told.unwrap_or_default());
    let history = history_note(&body["history_turns"])
        .map(|earlier| format!("{earlier}\n\n"))
        .unwrap_or_default();
    Ok(json!({
        "spec": start.spec,
        "fingerprint": start.fingerprint,
        "text": start.text,
        "attachments": start.attachments,
        "skills": start.skills,
        "grants": crate::host::process::run_grants(&ticket.id, Some(&body)),
        "run": run,
        "first": first.join("\n\n"),
        "history": history,
        "fresh": fresh,
        "resume": launch.resume,
        "rollbackBeforeTurn": launch.rollback_before_turn,
        "afterLimit": after_limit(ticket, &body),
    }))
}

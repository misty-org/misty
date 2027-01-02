//! The joining checklist of a shared workspace on this computer: the project, its setup and the agent. The background
//! program runs the turns.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use misty_agents::engine::approvals::ApprovalDecision;
use misty_agents::engine::engine::EngineKind;
use misty_agents::engine::harness::RequestAnswer;
use misty_core::project::shared_workspace::checkout::{self, Saved, Stopped};
use misty_core::project::shared_workspace::setup::{self, SetupView, StepEnd};
use misty_core::project::shared_workspace::suggest::{self, Suggestion};
use misty_core::project::shared_workspace::{turn_session, Place, SharedWorkspace};
use misty_core::protocol::messages::HostError;
use misty_core::protocol::{AuthState, ClientMessage, HostProviderStatus, Reply};
use misty_core::storage::store::Store;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{Emitter as _, State};
use tokio::sync::watch;

use super::person_window;
use crate::app::runtime::MistyRuntime;
use crate::engines::folder_grant::{link_own, unlink};
use crate::files::blocking;

const SETUP_EVENT: &str = "misty://shared-workspace-setup";
const IN_TURN: &str =
    "Your agent is working in this project. Wait until its turn is over, then try again.";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ProjectState {
    ready: bool,
    problem: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedWorkspaceHere {
    workspace_id: String,
    folder: Option<String>,
    project: ProjectState,
    setup: SetupView,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedWorkspaceAgent {
    engine_id: String,
    name: String,
    installed: bool,
    signed_in: bool,
    ready: bool,
    version: Option<String>,
    problem: Option<String>,
    setup_hint: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedWorkspaceSaved {
    saved: bool,
    commit: Option<String>,
    files: usize,
    problem: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SharedWorkspaceLeft {
    deleted: bool,
    problem: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SharedChatTurn {
    id: String,
    text: String,
    document: Value,
    created_at: String,
}

/// A private chat as the server wants it for a new shared workspace.
#[derive(Debug, PartialEq, Serialize)]
pub struct SharedChatExport {
    id: String,
    title: String,
    turns: Vec<SharedChatTurn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum StepState {
    Running,
    Done,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetupProgress {
    workspace_id: String,
    step: usize,
    line: Option<String>,
    state: StepState,
    exit_code: Option<i32>,
}

/// The setups that run now, and how to stop each.
static RUNNING: LazyLock<Mutex<HashMap<String, watch::Sender<bool>>>> =
    LazyLock::new(Mutex::default);

fn running() -> MutexGuard<'static, HashMap<String, watch::Sender<bool>>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One setup of a workspace at a time. Dropping it lets the next one start.
struct Setup {
    workspace: String,
    stop: watch::Receiver<bool>,
}

impl Setup {
    fn start(workspace: &str) -> Result<Self, String> {
        let mut running = running();
        if running.contains_key(workspace) {
            return Err("The setup is already running.".into());
        }
        let (send, stop) = watch::channel(false);
        running.insert(workspace.to_owned(), send);
        Ok(Self {
            workspace: workspace.to_owned(),
            stop,
        })
    }

    fn runs(workspace: &str) -> bool {
        running().contains_key(workspace)
    }

    fn stop(workspace: &str) {
        if let Some(send) = running().get(workspace) {
            let _ = send.send(true);
        }
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        running().remove(&self.workspace);
    }
}

fn place_of(workspace: &str) -> Result<Place, String> {
    Ok(Place::of(&crate::host::current_paths()?.dir, workspace))
}

fn look(place: &Place, workspace: &SharedWorkspace) -> SharedWorkspaceHere {
    let here = checkout::look(place, workspace);
    let mut setup = match &here.folder {
        Some(root) => setup::look(place, root, workspace),
        // The files the steps use aren't here yet, so there is nothing to approve.
        None => SetupView {
            version: workspace.setup_version,
            steps: workspace
                .setup
                .iter()
                .map(|step| setup::StepView {
                    argv: step.argv.clone(),
                    done: false,
                })
                .collect(),
            ..SetupView::default()
        },
    };
    setup.running = Setup::runs(&workspace.id);
    setup.ready &= !setup.running;
    SharedWorkspaceHere {
        workspace_id: workspace.id.clone(),
        project: ProjectState {
            ready: here.folder.is_some() && here.problem.is_none(),
            problem: here.problem,
        },
        folder: here
            .folder
            .map(|folder| folder.to_string_lossy().into_owned()),
        setup,
    }
}

/// What this computer has, with the checkout linked as a project so the file tree, search and Git work with it.
async fn look_and_link(
    store: Store,
    account: String,
    place: Place,
    workspace: SharedWorkspace,
) -> Result<SharedWorkspaceHere, String> {
    let here = blocking(move || Ok(look(&place, &workspace))).await?;
    if let Some(folder) = here.folder.as_ref().filter(|_| here.project.ready) {
        link_own(store, account, PathBuf::from(folder)).await?;
    }
    Ok(here)
}

#[tauri::command]
pub async fn shared_workspace_suggest(
    webview: tauri::Webview,
    folder: String,
) -> Result<Suggestion, String> {
    person_window(&webview)?;
    let folder = PathBuf::from(folder);
    if !folder.is_absolute() {
        return Err("Choose the project\u{2019}s folder.".into());
    }
    blocking(move || suggest::suggest(&folder)).await
}

#[tauri::command]
pub async fn shared_workspace_check(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    workspace: SharedWorkspace,
) -> Result<SharedWorkspaceHere, String> {
    person_window(&webview)?;
    workspace.checked()?;
    let place = place_of(&workspace.id)?;
    look_and_link(state.environment.store(), account, place, workspace).await
}

#[tauri::command]
pub async fn shared_workspace_get_project(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    workspace: SharedWorkspace,
) -> Result<SharedWorkspaceHere, String> {
    person_window(&webview)?;
    workspace.checked()?;
    let place = place_of(&workspace.id)?;
    let (at, about) = (place.clone(), workspace.clone());
    blocking(move || {
        if at.in_turn() {
            return Err(IN_TURN.into());
        }
        checkout::get(&at, &about)
    })
    .await?;
    look_and_link(state.environment.store(), account, place, workspace).await
}

/// Runs the steps that are left, and says after each how it went. Steps after a failed one don't run.
async fn run_steps(
    place: &Place,
    root: &Path,
    workspace: &SharedWorkspace,
    env: Vec<(String, String)>,
    stop: watch::Receiver<bool>,
    tell: impl Fn(SetupProgress),
) {
    let progress = |step, line, state, exit_code| SetupProgress {
        workspace_id: workspace.id.clone(),
        step,
        line,
        state,
        exit_code,
    };
    for (at, step) in workspace.setup.iter().enumerate().skip(setup::done(place)) {
        tell(progress(at, None, StepState::Running, None));
        let ended = setup::run_step(root, step, env.clone(), stop.clone(), |line| {
            tell(progress(at, Some(line), StepState::Running, None));
        })
        .await;
        match ended {
            Ok(StepEnd::Done) => {
                if let Err(why) = setup::step_done(place, root, workspace, at) {
                    tell(progress(at, Some(why), StepState::Running, None));
                    tell(progress(at, None, StepState::Failed, None));
                    return;
                }
                tell(progress(at, None, StepState::Done, Some(0)));
            }
            Ok(StepEnd::Failed(code)) => {
                tell(progress(at, None, StepState::Failed, code));
                return;
            }
            Ok(StepEnd::Stopped) => {
                tell(progress(at, None, StepState::Stopped, None));
                return;
            }
            Err(why) => {
                tell(progress(at, Some(why), StepState::Running, None));
                tell(progress(at, None, StepState::Failed, None));
                return;
            }
        }
    }
}

/// Runs the setup the person was shown. They pressed the button under it, which approves exactly that.
#[tauri::command]
pub async fn shared_workspace_run_setup(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    workspace: SharedWorkspace,
    fingerprint: String,
) -> Result<SharedWorkspaceHere, String> {
    person_window(&webview)?;
    workspace.checked()?;
    let place = place_of(&workspace.id)?;
    let running = Setup::start(&workspace.id)?;
    let (at, about) = (place.clone(), workspace.clone());
    let root = blocking(move || {
        if at.in_turn() {
            return Err(IN_TURN.into());
        }
        let here = checkout::look(&at, &about);
        let root = match (here.folder, here.problem) {
            (_, Some(problem)) => return Err(problem),
            (None, None) => return Err("Get the project first, then run its setup.".into()),
            (Some(root), None) => root,
        };
        setup::approve(&at, &root, &about, &fingerprint)?;
        Ok(root)
    })
    .await?;
    let env = misty_agents::engine::run_env::usual_run_env();
    run_steps(
        &place,
        &root,
        &workspace,
        env,
        running.stop.clone(),
        |progress| {
            let _ = app.emit(SETUP_EVENT, progress);
        },
    )
    .await;
    drop(running);
    look_and_link(state.environment.store(), account, place, workspace).await
}

#[tauri::command]
pub async fn shared_workspace_stop_setup(
    webview: tauri::Webview,
    workspace_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    Setup::stop(&workspace_id);
    Ok(())
}

fn agent_state(
    engine_id: &str,
    engine: Option<EngineKind>,
    found: Option<HostProviderStatus>,
) -> SharedWorkspaceAgent {
    let name = engine
        .map_or(engine_id, |engine| engine.display_name())
        .to_owned();
    let installed = found.as_ref().is_some_and(|agent| agent.installed);
    let signed_out = found
        .as_ref()
        .is_some_and(|agent| matches!(agent.auth_state, AuthState::SignedOut | AuthState::Expired));
    let problem = match engine {
        None => Some(
            "Misty doesn\u{2019}t know this agent. Update Misty, or pick another agent.".into(),
        ),
        Some(engine) => misty_agents::engine::shared_seed::sharing_problem(engine)
            .or_else(|| {
                (!installed).then(|| format!("{name} isn\u{2019}t installed on this computer."))
            })
            .or_else(|| {
                signed_out.then(|| format!("{name} isn\u{2019}t signed in on this computer."))
            }),
    };
    SharedWorkspaceAgent {
        engine_id: engine_id.to_owned(),
        name,
        installed,
        signed_in: installed && !signed_out,
        ready: problem.is_none(),
        version: found.as_ref().and_then(|agent| agent.version.clone()),
        setup_hint: found
            .filter(|_| problem.is_some())
            .and_then(|agent| agent.setup_hint),
        problem,
    }
}

/// Whether the workspace's agent can work on this computer. The background program looks, since it runs the turns.
#[tauri::command]
pub async fn shared_workspace_agent(
    webview: tauri::Webview,
    engine_id: String,
    refresh: Option<bool>,
) -> Result<SharedWorkspaceAgent, String> {
    person_window(&webview)?;
    let engine = EngineKind::from_id(&engine_id);
    let reply = crate::host::current()?
        .request(ClientMessage::ProvidersProbe {
            refresh: refresh.unwrap_or(false),
        })
        .await
        .map_err(crate::host::failed)?;
    let Reply::Providers(agents) = reply else {
        return Err("This computer couldn\u{2019}t say which agents it has.".into());
    };
    let id = engine.map_or(engine_id.as_str(), |engine| engine.id());
    let found = agents.into_iter().find(|agent| agent.id == id);
    Ok(agent_state(&engine_id, engine, found))
}

fn saved(end: Result<Saved, Stopped>) -> SharedWorkspaceSaved {
    match end {
        Ok(saved) => SharedWorkspaceSaved {
            saved: true,
            commit: saved.commit,
            files: saved.files,
            problem: None,
        },
        Err(why) => SharedWorkspaceSaved {
            problem: Some(why.words()),
            ..SharedWorkspaceSaved::default()
        },
    }
}

/// Sends what the person typed to the shared branch under their own Git name.
#[tauri::command]
pub async fn shared_workspace_save_edits(
    webview: tauri::Webview,
    workspace: SharedWorkspace,
) -> Result<SharedWorkspaceSaved, String> {
    person_window(&webview)?;
    workspace.checked()?;
    let place = place_of(&workspace.id)?;
    blocking(move || {
        if place.in_turn() {
            // The files may be half written, and the turn sends all of them when it ends.
            return Ok(SharedWorkspaceSaved {
                problem: Some(
                    "Your agent is working in this project. Its turn sends your changes too."
                        .into(),
                ),
                ..SharedWorkspaceSaved::default()
            });
        }
        Ok(saved(checkout::save_edits(&place, &workspace)))
    })
    .await
}

/// What the person decided, as the agent takes it. "Always" would outlive the workspace, so it counts for this turn.
fn answer_for(
    engine: Option<EngineKind>,
    decision: Option<ApprovalDecision>,
    answers: Option<Value>,
) -> RequestAnswer {
    match (decision, answers) {
        (Some(ApprovalDecision::AllowAlways), _) => {
            RequestAnswer::Approval(ApprovalDecision::AllowThread)
        }
        (Some(decision), _) => RequestAnswer::Approval(decision),
        (None, Some(answers)) => RequestAnswer::Input(answers),
        (None, None) if engine == Some(EngineKind::Claude) => RequestAnswer::Input(json!({})),
        (None, None) => RequestAnswer::Approval(ApprovalDecision::Deny),
    }
}

fn matching_open_turn(
    sessions: Vec<misty_core::protocol::EngineInfo>,
    session: &str,
    account: &str,
) -> Option<misty_core::protocol::EngineInfo> {
    sessions.into_iter().find(|open| {
        open.session == session
            && misty_agents::engine::approvals::same_owner(&open.account, account)
    })
}

#[tauri::command]
pub async fn shared_workspace_answer(
    webview: tauri::Webview,
    turn_id: String,
    request_id: String,
    decision: Option<ApprovalDecision>,
    answers: Option<Value>,
) -> Result<(), String> {
    person_window(&webview)?;
    let account = crate::host::signed_account().ok_or("Sign in to Misty first.")?;
    let hub = crate::host::current()?;
    let session = turn_session(&turn_id);
    let Reply::Engines(sessions) = hub
        .request(ClientMessage::EngineList)
        .await
        .map_err(crate::host::failed)?
    else {
        return Err("This computer couldn\u{2019}t say what its agents are doing.".into());
    };
    let open = matching_open_turn(sessions, &session, &account)
        .ok_or("That turn is over, or it runs on another computer.")?;
    let answer = answer_for(EngineKind::from_id(&open.engine), decision, answers);
    hub.request(ClientMessage::EngineAnswer {
        session,
        request: request_id,
        answer: serde_json::to_string(&answer).map_err(|error| error.to_string())?,
        by: account,
    })
    .await
    .map(|_| ())
    .map_err(|error| match error {
        HostError::Failed(why) => why,
        other => crate::host::failed(other),
    })
}

#[tauri::command]
pub async fn shared_workspace_export_chat(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation_id: String,
) -> Result<SharedChatExport, String> {
    person_window(&webview)?;
    let store = state.environment.store();
    blocking(move || export(&store, &account, &conversation_id)).await
}

fn export(store: &Store, account: &str, conversation: &str) -> Result<SharedChatExport, String> {
    let chat = crate::sessions::conversations::whole(store, account, conversation)
        .map_err(|error| error.to_string())?
        .ok_or("That chat isn\u{2019}t on this computer. Share it from the computer it was started on.")?;
    let turns = chat
        .turns
        .iter()
        .filter_map(|(started, document)| shared_turn(*started, document, &chat.folder))
        .collect();
    Ok(SharedChatExport {
        id: uuid::Uuid::new_v4().to_string(),
        title: misty_agents::engine::redact::redact_secrets(&chat.title),
        turns,
    })
}

/// One turn without what belongs to this computer: known secrets, paths outside the project, and the ids of the
/// private chat. None when nothing in it can be read.
fn shared_turn(started: i64, document: &str, folder: &str) -> Option<SharedChatTurn> {
    let clean = misty_agents::engine::clean_turn::clean_turn(document, folder)?;
    let mut document: Value = serde_json::from_str(&clean).ok()?;
    let id = uuid::Uuid::new_v4().to_string();
    let run = document.get_mut("run")?.as_object_mut()?;
    let text = run.get("prompt")?.as_str()?.trim().to_owned();
    if text.is_empty() {
        return None;
    }
    run.insert("id".into(), json!(id));
    run.insert("session_id".into(), json!(turn_session(&id)));
    let created_at = chrono::DateTime::from_timestamp_millis(started)?
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    Some(SharedChatTurn {
        id,
        text,
        document,
        created_at,
    })
}

/// Takes the workspace off this computer. Files with work nobody else has stay, whatever was asked.
#[tauri::command]
pub async fn shared_workspace_leave(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    workspace_id: String,
    delete_files: bool,
) -> Result<SharedWorkspaceLeft, String> {
    person_window(&webview)?;
    Setup::stop(&workspace_id);
    let place = place_of(&workspace_id)?;
    let folder = place.checkout();
    if place.in_turn() {
        return Err(IN_TURN.into());
    }
    if let Some(folder) = folder {
        unlink(
            state.environment.store(),
            account,
            folder.to_string_lossy().into_owned(),
        )
        .await?;
    }
    blocking(move || leave(&place, delete_files)).await
}

fn leave(place: &Place, delete: bool) -> Result<SharedWorkspaceLeft, String> {
    let kept = if delete {
        checkout::unsent(place, "")
    } else {
        None
    };
    let place_dir = place.dir().display().to_string();
    let deletes = delete && kept.is_none();
    place.forget(deletes)?;
    Ok(SharedWorkspaceLeft {
        deleted: deletes,
        problem: kept.map(|why| format!("{why} Misty kept its files in {place_dir}.")),
    })
}

#[cfg(test)]
#[path = "shared_workspace_tests.rs"]
mod tests;

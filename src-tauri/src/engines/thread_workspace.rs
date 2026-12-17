//! Local adaptation of T3's ThreadWorkspaceService (3230a8a3, MIT © T3 Tools Inc.).
//! Move the CLI's cwd only. Keep the thread ID, history, synced thread folder and
//! scheduled run records intact. Never turn checkout contents into synced files.
use crate::{
    agents::run_control::windows::account_of_window,
    app::runtime::MistyRuntime,
    browser::{app_windows, profiles},
    repository::commands,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use storage::store::Store;
use tauri::{Manager, Runtime, Webview};

mod binding;
mod promotion;
mod resume;
mod resume_check;
#[cfg(test)]
mod resume_tests;
#[cfg(test)]
mod tests;
mod verify;

const CHANGED: &str = "The private thread or computer changed. Reopen the thread and try again.";
const GRANT: &str = "Choose a linked working folder or switch back to the thread folder.";
const BUSY: &str = "Wait for this thread’s turns and queue to finish before moving it.";

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Owner {
    account: String,
    profile: String,
    window_id: String,
    space_id: String,
    channel_id: String,
    thread_id: String,
    agent_id: String,
    device_id: String,
    last_seq: u64,
    session_version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Target {
    Scratch,
    Directory {
        folder: String,
    },
    Project {
        #[serde(rename = "projectId")]
        project_id: String,
        folder: String,
    },
}
impl Target {
    fn folder(&self) -> Option<&str> {
        match self {
            Self::Scratch => None,
            Self::Project { folder, .. } | Self::Directory { folder } => Some(folder),
        }
    }

    fn validate(&self) -> Result<(), String> {
        if let Self::Project { project_id, .. } = self {
            if !app_windows::valid_key(project_id) {
                return Err(GRANT.into());
            }
        }
        if let Some(folder) = self.folder() {
            if !Path::new(folder).is_absolute()
                || folder.trim() != folder
                || folder.chars().any(char::is_control)
                || folder.split(['/', '\\']).any(|v| matches!(v, "." | ".."))
            {
                return Err(GRANT.into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    revision: String,
    target: Target,
}

struct Context {
    owner: Owner,
    label: String,
    epoch: u64,
    scope: String,
}

impl Context {
    fn new(owner: Owner, label: &str) -> Result<Self, String> {
        let ctx = Self {
            owner,
            label: label.to_string(),
            epoch: profiles::account_epoch(),
            scope: app_windows::current_scope(),
        };
        ctx.check()?;
        Ok(ctx)
    }

    fn check(&self) -> Result<(), String> {
        let o = &self.owner;
        let window = app_windows::window_state(&self.label).ok_or(CHANGED)?;
        if self.epoch != profiles::account_epoch()
            || self.scope != app_windows::current_scope()
            || self.scope.split_once('|').map(|v| v.1) != Some(o.account.as_str())
            || !app_windows::is_person_window(&self.label)
            || account_of_window(&self.label).as_ref() != Some(&o.account)
            || window.profile != o.profile
            || window.window_id != o.window_id
            || window.space.as_ref() != Some(&o.space_id)
            || ![
                &o.account,
                &o.profile,
                &o.window_id,
                &o.space_id,
                &o.channel_id,
                &o.thread_id,
                &o.agent_id,
                &o.device_id,
            ]
            .into_iter()
            .all(|id| app_windows::valid_key(id))
            || crate::server_api::device().map(|d| d.0).as_ref() != Some(&o.device_id)
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    fn idle(&self) -> Result<(), String> {
        self.check()?;
        if super::runs::thread_busy(&self.owner.account, &self.owner.thread_id) {
            return Err(BUSY.into());
        }
        Ok(())
    }
}

#[tauri::command]
pub async fn thread_workspace_read<R: Runtime>(
    webview: Webview<R>,
    owner: Owner,
) -> Result<Snapshot, String> {
    crate::project::person_window(&webview)?;
    let ctx = Context::new(owner, webview.label())?;
    ctx.idle()?;
    ctx.verify(None, None).await?;
    let db = webview.state::<MistyRuntime>().environment.store();
    let key = ctx.key();
    let result = super::commands::blocking(move || binding::read(&db, &key)).await?;
    ctx.idle()?;
    Ok(result)
}

#[tauri::command]
pub async fn thread_workspace_move<R: Runtime>(
    webview: Webview<R>,
    owner: Owner,
    expected: Snapshot,
    target: Target,
) -> Result<Snapshot, String> {
    crate::project::person_window(&webview)?;
    let ctx = Context::new(owner, webview.label())?;
    let guard = binding::reserve(&ctx.owner.account, &ctx.owner.thread_id)?;
    ctx.idle()?;
    target.validate()?;
    if let Some(path) = target.folder() {
        crate::project::workspace_folder(&webview, &ctx.owner.account, path).await?;
    }
    ctx.verify(Some(&target), None).await?;
    let runtime = webview.state::<MistyRuntime>();
    let db = runtime.environment.store();
    let protected = commands::protected(&runtime);
    super::commands::blocking(move || {
        let _guard = guard;
        binding::change(&db, &ctx.key(), &expected, target, &protected, || {
            ctx.idle()
        })
    })
    .await
}

#[tauri::command]
pub async fn thread_workspace_promote<R: Runtime>(
    webview: Webview<R>,
    owner: Owner,
    expected: Snapshot,
    name: String,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let ctx = Context::new(owner, webview.label())?;
    let _guard = binding::reserve(&ctx.owner.account, &ctx.owner.thread_id)?;
    ctx.idle()?;
    ctx.verify(None, None).await?;
    let db = webview.state::<MistyRuntime>().environment.store();
    let key = ctx.key();
    let thread = ctx.owner.thread_id.clone();
    super::commands::blocking(move || promotion::managed(&db, &key, &expected, &thread)).await?;
    ctx.idle()?;
    let server = crate::server_api::active_for_scope(&ctx.scope)?;
    let project = promotion::create(&ctx.owner, &server, &name).await?;
    ctx.check()?;
    Ok(project)
}

#[tauri::command]
pub async fn thread_workspace_bind_session<R: Runtime>(
    webview: Webview<R>,
    request: resume::BindSessionRequest,
) -> Result<resume::BoundSessionResult, String> {
    resume::bind_session(webview, request).await
}

pub(super) struct Selected {
    ctx: Context,
    snapshot: Snapshot,
    pub(super) folder: PathBuf,
    pub(super) native_session: Option<String>,
    engine: String,
    agent_device: String,
    prompt: String,
}
impl Selected {
    pub(super) fn revision(&self) -> &str {
        &self.snapshot.revision
    }

    pub(super) async fn check(&self, app: &tauri::AppHandle) -> Result<(), String> {
        self.ctx
            .verify(Some(&self.snapshot.target), Some(&self.prompt))
            .await?;
        let runtime = app.state::<MistyRuntime>();
        // The local agent device and the server-registered computer use distinct IDs.
        let device = runtime
            .agents
            .device_snapshot()
            .await
            .map_err(|_| CHANGED)?;
        if device["device"]["status"] != "online" || device["device"]["id"] != self.agent_device {
            return Err(CHANGED.into());
        }
        let db = runtime.environment.store();
        let protected = commands::protected(&runtime);
        let (key, snapshot, engine, expected_native) = (
            self.ctx.key(),
            self.snapshot.clone(),
            self.engine.clone(),
            self.native_session.clone(),
        );
        let (folder, native) = super::commands::blocking(move || {
            let folder = binding::resolve(&db, &key, &snapshot, &protected)?;
            let native = resume::resolve_native(&db, &key, &snapshot, &engine, &folder)?;
            Ok((folder, native))
        })
        .await?;
        if folder != self.folder || native != expected_native {
            return Err(CHANGED.into());
        }
        self.ctx.check()
    }
}

// A normal thread pays only a local lookup. No server call is made for an
// unmodified thread. A missing grant must never silently redirect a changed turn.
pub(super) async fn select(
    app: &tauri::AppHandle,
    body: &Value,
    caller: Option<&str>,
) -> Result<Option<Selected>, String> {
    let (Some(account), Some(thread)) =
        (body["account"].as_str(), body["conversation_id"].as_str())
    else {
        return Ok(None);
    };
    if thread.is_empty() || !body["engine"]["channel"].is_string() {
        return Ok(None);
    }
    let runtime = app.state::<MistyRuntime>();
    let db = runtime.environment.store();
    let (a, t) = (account.to_owned(), thread.to_owned());
    let found = super::commands::blocking(move || binding::lookup(&db, &a, &t)).await?;
    let Some((key, snapshot)) = found else {
        return Ok(None);
    };
    let label = caller.ok_or(CHANGED)?;
    let window = app_windows::window_state(label).ok_or(CHANGED)?;
    let mut owner = key.owner(window.window_id);
    owner.device_id = crate::server_api::device().ok_or(CHANGED)?.0;
    if !owner.matches_launch(body, label) {
        return Err(CHANGED.into());
    }
    let ctx = Context::new(owner, label)?;
    let current_key = ctx.key();
    let snapshot = key.for_registration(&current_key, snapshot)?;
    let key = current_key;
    let prompt = body["thread_prompt_id"]
        .as_str()
        .filter(|p| app_windows::valid_key(p))
        .ok_or(CHANGED)?
        .to_owned();
    ctx.verify(Some(&snapshot.target), Some(&prompt)).await?;
    let agent_device = body["origin_device_id"].as_str().ok_or(CHANGED)?.to_owned();
    let engine = body["engine"]["id"].as_str().unwrap_or_default().to_owned();
    let fresh_requested = body["engine"]["fresh"].as_bool() == Some(true);
    let db = runtime.environment.store();
    let protected = commands::protected(&runtime);
    let saved = snapshot.clone();
    let engine_for_resolve = engine.clone();
    let (folder, native_session) = super::commands::blocking(move || {
        let folder = binding::resolve(&db, &key, &saved, &protected)?;
        let native = resume::resolve_native(&db, &key, &saved, &engine_for_resolve, &folder)?;
        Ok((folder, native))
    })
    .await?;
    if native_session.is_some() && fresh_requested {
        return Err(CHANGED.into());
    }
    ctx.check()?;
    Ok(Some(Selected {
        ctx,
        snapshot,
        folder,
        native_session,
        engine,
        agent_device,
        prompt,
    }))
}

pub(super) use binding::{accepts_session, allow_adoption, forget, reserve};
pub(crate) use resume::{discover_bound, is_native_bound, is_native_bound_conn};

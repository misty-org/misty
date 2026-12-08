use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, State, Webview};

fn lease_diagnostic(reason: &str, task: &str, window: &str) {
    if cfg!(debug_assertions) {
        eprintln!("agent_native_lease reason={reason} task={task} window={window}");
    }
}

#[derive(Default)]
pub struct AgentWorkspaceState(Mutex<WorkspaceState>);
#[derive(Default)]
struct WorkspaceState {
    leases: HashMap<String, Lease>,
    scopes: HashMap<String, Scope>,
}
struct Lease {
    agent: String,
    account: String,
    window: String,
    expires: Instant,
    background: bool,
}
struct Scope {
    agent: String,
    account: String,
    window: String,
    task: String,
}

#[tauri::command]
pub fn agent_workspace_acquire(
    webview: Webview,
    state: State<'_, AgentWorkspaceState>,
    request: LeaseRequest,
) -> Result<LeaseResult, String> {
    let mut inner = state.0.lock().map_err(|_| "agent_workspace_unavailable")?;
    let task = request.task_id.clone();
    let renewing = request.renew;
    let window = webview.window();
    let result = acquire_lease(&mut inner, window.label(), request).map_err(|error| {
        lease_diagnostic(&format!("acquire_failed:{error}"), &task, window.label());
        error
    })?;
    lease_diagnostic(
        if renewing { "renewed" } else { "acquired" },
        &task,
        window.label(),
    );
    drop(inner);
    crate::agents::window_control::renew(&task);
    Ok(result)
}

fn acquire_lease(
    inner: &mut WorkspaceState,
    window: &str,
    request: LeaseRequest,
) -> Result<LeaseResult, String> {
    if [&request.account_id, &request.agent_id, &request.task_id]
        .iter()
        .any(|s| s.is_empty() || s.len() > 256)
        || request.space_id.len() > 256
    {
        return Err("invalid_agent_task".into());
    }
    let now = Instant::now();
    inner.leases.retain(|task, lease| {
        if lease.expires <= now {
            lease_diagnostic("expired_pruned", task, &lease.window);
            false
        } else {
            true
        }
    });
    let window = window.to_owned();
    if request.renew && !inner.leases.contains_key(&request.task_id) {
        return Err("agent_task_paused".into());
    }
    if !request.background
        && inner.leases.iter().any(|(id, lease)| {
            id != &request.task_id
                && !lease.background
                && (lease.window == window
                    || lease.agent == request.agent_id && lease.account == request.account_id)
        })
    {
        return Err("agent_busy: this agent or window already has an active task".into());
    }
    if let Some(lease) = inner.leases.get(&request.task_id) {
        if lease.window != window
            || lease.agent != request.agent_id
            || lease.account != request.account_id
        {
            return Err("agent_task_mismatch".into());
        }
    }
    inner.leases.insert(
        request.task_id.clone(),
        Lease {
            agent: request.agent_id,
            account: request.account_id,
            window: window.clone(),
            expires: Instant::now()
                + Duration::from_secs(if request.background { 600 } else { 30 }),
            background: request.background,
        },
    );
    Ok(LeaseResult {
        window_label: window,
        task_id: request.task_id,
    })
}
#[tauri::command]
pub fn agent_workspace_release<R: tauri::Runtime>(
    webview: Webview<R>,
    state: State<'_, AgentWorkspaceState>,
    task_id: String,
) -> Result<(), String> {
    let mut inner = state.0.lock().map_err(|_| "agent_workspace_unavailable")?;
    if inner
        .leases
        .get(&task_id)
        .is_some_and(|lease| lease.window != webview.window().label())
    {
        return Err("agent_task_mismatch".into());
    }
    lease_diagnostic("owner_released", &task_id, webview.window().label());
    inner.leases.remove(&task_id);
    drop(inner);
    crate::agents::window_control::stop(&task_id);
    Ok(())
}
#[tauri::command]
pub fn agent_workspace_bind_scope(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AgentWorkspaceState>,
    task_id: String,
    scope_id: String,
    previous_task_id: Option<String>,
) -> Result<(), String> {
    let mut inner = state.0.lock().map_err(|_| "agent_workspace_unavailable")?;
    let lease = inner
        .leases
        .get(&task_id)
        .filter(|lease| lease.window == webview.window().label() && lease.expires > Instant::now())
        .ok_or("agent_task_paused")?;
    let scope = Scope {
        agent: lease.agent.clone(),
        account: lease.account.clone(),
        window: lease.window.clone(),
        task: task_id.clone(),
    };
    if let Some(previous) = previous_task_id {
        let old = inner.scopes.get(&scope_id).ok_or("agent_task_mismatch")?;
        if old.task != previous
            || old.agent != scope.agent
            || old.account != scope.account
            || old.window != scope.window
        {
            return Err("agent_task_mismatch".into());
        }
        crate::browser::resume_task_downloads(&app, &scope_id, &scope.agent, &previous, &task_id)?;
    }
    inner.scopes.insert(scope_id, scope);
    Ok(())
}

mod requests;
pub use requests::*;
mod authority;
pub(crate) use authority::stop_account_tasks;
pub use authority::{authorize_scope, authorize_window_task, task_window};

#[cfg(test)]
#[path = "commands_tests.rs"]
mod commands_tests;
#[cfg(test)]
mod tests;

use serde_json::{json, Value};
use tauri::{Manager, Runtime};

use super::{
    apps::{self, on_store},
    grants, requests,
    tools::{rejected, Failure},
    AccountStore,
};
use crate::app::runtime::MistyRuntime;
use misty_core::storage::store::Store;

const THIS_COMPUTER: &str = "this_computer";

fn person(webview: &tauri::Webview) -> Result<String, Failure> {
    person_of(webview.label())
}

fn person_of(label: &str) -> Result<String, Failure> {
    if crate::browser::app_windows::is_person_window(label) {
        Ok(super::window_account(label))
    } else {
        Err(rejected(
            "not_allowed",
            "Only a profile's window can use connected apps.",
        ))
    }
}

async fn account_for(
    app: &tauri::AppHandle,
    webview: &tauri::Webview,
    run_id: Option<&str>,
) -> Result<String, Failure> {
    let window = person(webview)?;
    let Some(run_id) = run_id else {
        return Ok(window);
    };
    Ok(
        crate::agents::run_control::tool_gate::facts_of_run(app, run_id)
            .await
            .account,
    )
}

fn device_store<R: Runtime>(app: &tauri::AppHandle<R>) -> Store {
    app.state::<MistyRuntime>().environment.store()
}

fn store<R: Runtime>(app: &tauri::AppHandle<R>, account: &str) -> AccountStore {
    AccountStore::new(device_store(app), account)
}

fn missing_request() -> Failure {
    rejected("not_found", "That request does not exist.")
}

#[tauri::command]
pub async fn apps_request_get(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    id: String,
    run_id: Option<String>,
) -> Result<Value, Failure> {
    let account = account_for(&app, &webview, run_id.as_deref()).await?;
    request_of(&store(&app, &account), &id).await
}

async fn request_of(store: &AccountStore, id: &str) -> Result<Value, Failure> {
    let request = apps::current_request(store, id)
        .await
        .map_err(|message| rejected("apps_storage", message))?
        .ok_or_else(missing_request)?;
    Ok(json!({ "request": request.view() }))
}

#[tauri::command]
pub async fn apps_request_decide(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    id: String,
    decision: String,
) -> Result<Value, Failure> {
    let account = person(&webview)?;
    decide_on(&store(&app, &account), id, decision).await
}

async fn decide_on(store: &AccountStore, id: String, decision: String) -> Result<Value, Failure> {
    let request = on_store(store, move |store| requests::decide(store, &id, &decision))
        .await
        .map_err(|message| rejected("request_stale", message))?;
    Ok(json!({ "request": request.view() }))
}

#[tauri::command]
pub async fn apps_grants_list(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<Value, Failure> {
    let account = person(&webview)?;
    grants_of(&store(&app, &account)).await
}

async fn grants_of(store: &AccountStore) -> Result<Value, Failure> {
    let grants = on_store(store, grants::grants)
        .await
        .map_err(|message| rejected("apps_storage", message))?;
    let moment = |at: i64| {
        chrono::DateTime::from_timestamp_millis(at)
            .unwrap_or_default()
            .to_rfc3339()
    };
    let items: Vec<Value> = grants
        .iter()
        .map(|grant| {
            let mut label = grant.label.clone();
            if let Some(first) = label.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            let mut item = json!({
                "id": grant.id,
                "agent_id": THIS_COMPUTER,
                "agent_name": "All agents",
                "action": grant.action,
                "scope_kind": grant.scope_kind,
                "scope_id": grant.scope_id,
                "label": label,
                "created_at": moment(grant.created_at),
                "use_count": grant.use_count,
            });
            if let Some(used) = grant.last_used_at {
                item["last_used_at"] = json!(moment(used));
            }
            item
        })
        .collect();
    Ok(json!({ "grants": items }))
}

#[tauri::command]
pub async fn apps_grants_revoke(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    id: Option<String>,
) -> Result<(), Failure> {
    let account = person(&webview)?;
    revoke_on(&store(&app, &account), id).await
}

async fn revoke_on(store: &AccountStore, id: Option<String>) -> Result<(), Failure> {
    on_store(store, move |store| {
        grants::revoke_grants(store, id.as_deref())
    })
    .await
    .map_err(|message| rejected("apps_storage", message))
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod seam_tests;

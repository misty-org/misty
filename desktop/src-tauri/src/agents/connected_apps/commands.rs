use serde_json::{json, Value};
use tauri::{Manager, Runtime};

use super::{
    apps::{self, on_store},
    execute, grants, requests,
    tools::{self, rejected, Failure},
    AccountStore,
};
use crate::app::runtime::MistyRuntime;
use storage::store::Store;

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

fn allowed_connection_ids(run_id: &str) -> Option<std::collections::HashSet<String>> {
    let body = crate::engines::runs::request_of(run_id)?;
    let list = body.get("enabled_connection_ids")?.as_array()?;
    Some(
        list.iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
    )
}

#[tauri::command]
pub async fn apps_tool_search(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    run_id: String,
    queries: Vec<String>,
) -> Result<tools::Search, Failure> {
    let account = account_for(&app, &webview, Some(&run_id)).await?;
    let allowed = allowed_connection_ids(&run_id);
    let mut found = tools::Search {
        found: Default::default(),
        accounts: Vec::new(),
    };
    let direct =
        super::direct::tools::search_into(&account, &queries, &mut found.found, allowed.as_ref())
            .await;
    found.accounts.extend(direct);
    if found.found.results.is_empty() && found.accounts.is_empty() {
        return Err(rejected("apps_not_connected", tools::NOT_CONNECTED));
    }
    Ok(found)
}

#[tauri::command]
pub async fn apps_tool_schemas(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    run_id: String,
    tool_slugs: Vec<String>,
) -> Result<Value, Failure> {
    let account = account_for(&app, &webview, Some(&run_id)).await?;
    let direct: Vec<String> = tool_slugs
        .into_iter()
        .filter(|slug| super::direct::tools::is_direct(slug))
        .collect();
    let mut schemas = json!({});
    if !direct.is_empty() {
        let found = super::direct::tools::schemas(&account, &direct).await;
        if let Some(map) = schemas.as_object_mut() {
            map.insert("direct_tool_schemas".to_owned(), json!(found));
        }
    }
    Ok(schemas)
}

#[tauri::command]
pub async fn apps_tool_connected(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    run_id: String,
) -> Result<Vec<tools::ActiveAccount>, Failure> {
    let account = account_for(&app, &webview, Some(&run_id)).await?;
    let allowed = allowed_connection_ids(&run_id);
    let raw = super::direct::tools::connections(&account).await?;
    let direct: Vec<_> = match allowed {
        Some(ref set) => raw
            .into_iter()
            .filter(|connection| set.contains(&connection.id))
            .collect(),
        None => raw,
    };
    Ok(super::direct::tools::active(&direct))
}

#[tauri::command]
pub async fn apps_tool_execute(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    run_id: String,
    tool_slug: String,
    arguments: Value,
    account: String,
) -> Result<execute::Executed, Failure> {
    person(&webview)?;
    let account_choice = account.clone();
    let allowed = allowed_connection_ids(&run_id);
    let facts = crate::agents::run_control::tool_gate::facts_of_run(&app, &run_id).await;
    let settings = crate::agents::run_control::tool_gate::agent_settings(&device_store(&app));
    let mode = mode_of(
        facts.bypass,
        settings.app_actions_ask,
        settings.site_blocks.is_some(),
    );
    known_tool(&tool_slug)?;
    let account = facts.account.clone();
    super::direct::tools::execute(
        &account,
        &store(&app, &facts.account),
        execute::ExecuteCall {
            run_id,
            tool_slug,
            arguments,
            account: account_choice,
            mode: mode.to_owned(),
        },
        allowed.as_ref(),
    )
    .await
}

fn known_tool(tool_slug: &str) -> Result<(), Failure> {
    if super::direct::tools::is_direct(tool_slug) {
        Ok(())
    } else {
        Err(rejected(
            "invalid_request",
            format!("Unknown app tool {tool_slug}. Use integration_search to find exact slugs."),
        ))
    }
}

fn mode_of(asks_nothing: bool, actions_ask: bool, settings_read: bool) -> &'static str {
    if asks_nothing && !actions_ask && settings_read {
        "auto"
    } else {
        "ask"
    }
}

#[tauri::command]
pub async fn apps_request_show(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    run_id: String,
    id: String,
) -> Result<(), Failure> {
    let account = account_for(&app, &webview, Some(&run_id)).await?;
    let event = request_event(&store(&app, &account), &run_id, id).await?;
    crate::agents::run_control::local_runs::publish_native(&app, &run_id, &event);
    Ok(())
}

async fn request_event(store: &AccountStore, run_id: &str, id: String) -> Result<Value, Failure> {
    let owned = run_id.to_owned();
    let request = on_store(store, move |store| requests::get(store, &id))
        .await
        .map_err(|message| rejected("apps_storage", message))?
        .filter(|request| request.run_id == owned)
        .ok_or_else(missing_request)?;
    Ok(json!({
        "id": format!("app-request-{}-{}", request.id, request.state),
        "type": "app.request",
        "appRequest": request.view(),
    }))
}

#[cfg(test)]
mod tests {
    use super::mode_of;

    #[test]
    fn the_runs_mode_decides_and_settings_only_make_it_stricter() {
        assert_eq!(mode_of(true, false, true), "auto");
        assert_eq!(mode_of(false, false, true), "ask");
        assert_eq!(mode_of(true, true, true), "ask");
        assert_eq!(mode_of(true, false, false), "ask");
    }

    #[test]
    fn an_accept_edits_run_pauses_app_writes_for_the_person() {
        use crate::agents::run_control::tool_policy::RunFacts;
        let of =
            |mode: &str| RunFacts::of_request("r", &serde_json::json!({ "permission_mode": mode }));
        let edits = of("auto");
        assert!(edits.accepts_edits);
        assert_eq!(mode_of(edits.bypass, false, true), "ask");
        let no_asking = RunFacts::of_request(
            "r",
            &serde_json::json!({ "engine": { "id": "claude" }, "permission_mode": "bypass" }),
        );
        let sandboxed =
            crate::engines::engine_by_id("claude").is_some_and(|claude| claude.folder_sandbox());
        assert_eq!(
            mode_of(no_asking.bypass, false, true),
            if sandboxed { "auto" } else { "ask" }
        );
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod seam_tests;

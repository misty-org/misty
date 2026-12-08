use tauri::Webview;

use super::mcp;
use crate::project::person_window;

#[tauri::command]
pub fn space_app_tools_standby(
    webview: Webview,
    app_id: String,
    space_id: Option<String>,
    tools: Vec<serde_json::Value>,
) -> Result<usize, String> {
    person_window(&webview)?;
    mcp::register_standby(webview.label(), &app_id, space_id.as_deref(), &tools)
}

#[tauri::command]
pub fn space_app_tools_withdraw(webview: Webview, app_id: String) -> Result<(), String> {
    person_window(&webview)?;
    mcp::unregister_standby(webview.label(), &app_id);
    Ok(())
}

#[derive(serde::Deserialize)]
pub struct AppAbout {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    brief: Option<String>,
    #[serde(default)]
    category: Option<String>,
}

#[tauri::command]
pub fn space_apps_describe(webview: Webview, apps: Vec<AppAbout>) -> Result<(), String> {
    person_window(&webview)?;
    mcp::describe(
        apps.into_iter()
            .map(|app| {
                (
                    app.id,
                    mcp::About {
                        name: app.name,
                        description: app.description,
                        brief: app.brief.filter(|brief| !brief.trim().is_empty()),
                        category: app.category.and_then(|category| {
                            serde_json::from_value(serde_json::Value::String(category)).ok()
                        }),
                    },
                )
            })
            .collect(),
    );
    Ok(())
}

//! The Automations page's way to the background program, which has the workflows and runs them.

use misty_core::protocol::{ClientMessage, Reply};

use super::commands::{ask, person_window};

/// Asks one thing about the workflows, as JSON, and answers in JSON.
#[tauri::command]
pub async fn host_workflows(webview: tauri::Webview, asked: String) -> Result<String, String> {
    person_window(&webview)?;
    match ask(ClientMessage::Workflows { ask: asked }).await? {
        Reply::Json(answer) => Ok(answer),
        _ => Err("Misty's background program is an older version. Restart Misty.".into()),
    }
}

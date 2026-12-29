//! The way from a Bot's settings and its screen to the background program, which runs the Bot's own computer.

use misty_core::protocol::{ClientMessage, Reply};

use super::commands::{ask, person_window};

/// Asks one thing about a Bot's own computer, as JSON, and answers in JSON.
#[tauri::command]
pub async fn host_bot_computer(webview: tauri::Webview, asked: String) -> Result<String, String> {
    person_window(&webview)?;
    match ask(ClientMessage::BotComputer { ask: asked }).await? {
        Reply::Json(answer) => Ok(answer),
        _ => Err("Misty's background program is an older version. Restart Misty.".into()),
    }
}

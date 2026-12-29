//! Chats that go on by themselves, after an agent they started ended or a Bot answered. The background program keeps
//! what waits; a window runs it as the chat's next turn, and shows the turns that ran while no window was open.

use std::time::Duration;

use misty_core::protocol::agent_runs::{
    read, write, AgentNotice, ChatAgent, ChatTurnAsk, OwnChatTurn, WaitingChatTurn,
};
use misty_core::protocol::{ClientMessage, Reply};
use serde::de::DeserializeOwned;
use tauri::{AppHandle, Emitter};

use super::commands::{ask, person_window};
use crate::engines::own_turns::{show, Shown};

const NOTICE: &str = "misty://chat-turns";
const FIND_AGENTS: Duration = Duration::from_secs(10);

/// Passes on what the background program says about these chats: `AgentNotice::ChatWaiting`, `ChatAgents`, `ChatTurn`
/// or `WakeEnded`, as JSON.
pub(crate) fn tell(app: &AppHandle, notice: &AgentNotice) {
    let _ = app.emit(NOTICE, notice);
}

async fn asked(about: ChatTurnAsk) -> Result<String, String> {
    let ask_text = write(&about);
    match ask(ClientMessage::ChatTurns { ask: ask_text }).await? {
        Reply::Json(answer) => Ok(answer),
        _ => Err("Misty's background program is an older version. Restart Misty.".into()),
    }
}

async fn answer<T: DeserializeOwned>(about: ChatTurnAsk) -> Result<T, String> {
    read(&asked(about).await?)
}

/// Takes what waits for a chat, or `None` when nothing does or something else has it.
#[tauri::command]
pub async fn host_chat_turn_take(
    webview: tauri::Webview,
    session_id: String,
) -> Result<Option<WaitingChatTurn>, String> {
    person_window(&webview)?;
    answer(ChatTurnAsk::Take { session_id }).await
}

/// Says which run a taken turn is, right before it starts, and answers whether it may. Without a run, the turn goes
/// back to the background program.
#[tauri::command]
pub async fn host_chat_turn_run(
    webview: tauri::Webview,
    turn: String,
    run_id: Option<String>,
) -> Result<bool, String> {
    person_window(&webview)?;
    let run_id = run_id.unwrap_or_default();
    answer(ChatTurnAsk::Run { turn, run_id }).await
}

/// The turns that ran with no window open and aren't in their conversations yet, ready to be followed by their run.
/// It also waits for the agents that kept working while the app was closed, so nothing takes them for ones that ended.
#[tauri::command]
pub async fn host_chat_turns_own(webview: tauri::Webview) -> Result<Vec<Shown>, String> {
    person_window(&webview)?;
    super::adopt::wait_found(super::signed_account, FIND_AGENTS).await;
    let turns: Vec<OwnChatTurn> = answer(ChatTurnAsk::Own).await?;
    let account = super::signed_account().unwrap_or_default();
    Ok(show(turns, &account).await)
}

/// Says that these turns are in their conversations now.
#[tauri::command]
pub async fn host_chat_turns_shown(
    webview: tauri::Webview,
    run_ids: Vec<String>,
) -> Result<(), String> {
    person_window(&webview)?;
    asked(ChatTurnAsk::Shown { run_ids }).await.map(drop)
}

/// The agents a chat started that still work.
#[tauri::command]
pub async fn host_chat_agents(
    webview: tauri::Webview,
    session_id: String,
) -> Result<Vec<ChatAgent>, String> {
    person_window(&webview)?;
    answer(ChatTurnAsk::Agents { session_id }).await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_window_reads_a_notice_by_its_type() {
        let notice = AgentNotice::WakeEnded {
            session_id: "chat-1".into(),
            message: "Over.".into(),
        };
        assert_eq!(
            serde_json::to_value(&notice).unwrap(),
            json!({ "type": "wake_ended", "session_id": "chat-1", "message": "Over." })
        );
    }

    #[test]
    fn a_turn_nobody_waits_for_is_none() {
        assert_eq!(read::<Option<WaitingChatTurn>>("null").unwrap(), None);
        let taken = read::<Option<WaitingChatTurn>>(
            r#"{"turn":"wake-1","session_id":"chat-1","prompt":"An agent finished."}"#,
        );
        assert_eq!(taken.unwrap().unwrap().turn, "wake-1");
    }
}

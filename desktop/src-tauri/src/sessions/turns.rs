//! What a Bot was asked and what it answered, so its thread is there after a restart.

use rusqlite::params;
use serde::{Deserialize, Serialize};
use storage::store::Store;
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BotTurn {
    pub session_id: String,
    pub turn_seq: i64,
    pub user_prompt: String,
    pub assistant_reply: String,
    pub created_at: i64,
}

fn record(store: &Store, turn: &BotTurn) -> rusqlite::Result<()> {
    store.connect()?.execute(
        "INSERT INTO thread_turns (session_id, turn_seq, user_prompt, assistant_reply, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(session_id, turn_seq) DO UPDATE SET
            user_prompt = excluded.user_prompt,
            assistant_reply = excluded.assistant_reply",
        params![
            turn.session_id,
            turn.turn_seq,
            turn.user_prompt,
            turn.assistant_reply,
            turn.created_at,
        ],
    )?;
    Ok(())
}

fn list(store: &Store, session_id: &str) -> rusqlite::Result<Vec<BotTurn>> {
    let connection = store.connect()?;
    let mut statement = connection.prepare(
        "SELECT session_id, turn_seq, user_prompt, assistant_reply, created_at
         FROM thread_turns WHERE session_id = ?1 ORDER BY turn_seq",
    )?;
    let turns = statement.query_map(params![session_id], |row| {
        Ok(BotTurn {
            session_id: row.get(0)?,
            turn_seq: row.get(1)?,
            user_prompt: row.get(2)?,
            assistant_reply: row.get(3)?,
            created_at: row.get(4)?,
        })
    })?;
    turns.collect()
}

#[tauri::command]
pub fn bot_turn_record(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    turn: BotTurn,
) -> Result<(), String> {
    person_window(&webview)?;
    record(&state.environment.store(), &turn).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn bot_turns_list(
    state: State<'_, MistyRuntime>,
    session_id: String,
) -> Result<Vec<BotTurn>, String> {
    list(&state.environment.store(), &session_id).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bots_turns_come_back_in_order_with_the_names_the_app_reads() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::at(directory.path().join("misty.db"));
        for turn_seq in [2, 1] {
            let turn = BotTurn {
                session_id: "s".into(),
                turn_seq,
                user_prompt: format!("ask {turn_seq}"),
                assistant_reply: "done".into(),
                created_at: 1,
            };
            record(&store, &turn).unwrap();
        }
        let turns = list(&store, "s").unwrap();
        assert_eq!(
            turns.iter().map(|turn| turn.turn_seq).collect::<Vec<_>>(),
            [1, 2]
        );
        let json = serde_json::to_value(&turns[0]).unwrap();
        assert_eq!(json["userPrompt"], "ask 1");
        assert_eq!(json["assistantReply"], "done");
    }
}

// Read-only projection for one live mode PTY. Never accept a renderer-supplied path,
// agent, session id or conversation id. Never use the restore command to resume a CLI.
use super::{host_error, linked_path, mode_folder, person_window, ModeOwner, ELSEWHERE};
use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;
use protocol::{AgentState, ClientMessage, Reply, TerminalInfo};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use storage::store::Store;
use tauri::Manager;

#[derive(Serialize)]
pub struct TerminalChat {
    engine: String,
    // Orca's Copy Session ID uses the provider ID of the verified leaf.
    // Never substitute a PTY, conversation or window identifier.
    #[serde(rename = "sessionId")]
    session_id: String,
    title: String,
    messages: Vec<ChatLine>,
}

#[derive(Serialize)]
struct ChatLine {
    role: String,
    text: String,
}

#[derive(Clone, PartialEq, Eq)]
struct Identity {
    engine: String,
    session: String,
}

fn identity(terminal: &TerminalInfo, id: &str, window: &str, folder: &Path) -> Option<Identity> {
    if terminal.id != id
        || terminal.window != window
        || terminal.folder != folder
        || terminal.cwd.as_deref().is_some_and(|cwd| cwd != folder)
        || !terminal.running
        || terminal.state == AgentState::Blocked
    {
        return None;
    }
    let [engine, flag, session] = terminal.resume_command.as_deref()? else {
        return None;
    };
    if terminal.agent.as_ref()? != engine
        || !matches!(
            (engine.as_str(), flag.as_str()),
            ("claude" | "grok", "--resume") | ("codex", "resume") | ("agy", "--conversation")
        )
        || session.is_empty()
        || session.len() > 512
        || session.starts_with('-')
        || session
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }
    Some(Identity {
        engine: engine.clone(),
        session: session.clone(),
    })
}

async fn foreground(id: &str, window: &str, folder: &Path) -> Result<Option<Identity>, String> {
    let reply = crate::host::current()?
        .request(ClientMessage::TerminalList)
        .await
        .map_err(host_error)?;
    let Reply::Terminals(terminals) = reply else {
        return Ok(None);
    };
    Ok(terminals
        .iter()
        .find_map(|terminal| identity(terminal, id, window, folder)))
}

fn stored_chat(
    db: &Store,
    owner: &ModeOwner,
    folder: &Path,
    identity: &Identity,
) -> rusqlite::Result<Option<TerminalChat>> {
    let mut connection = db.connect()?;
    let transaction = connection.transaction()?;
    let Some(folder) = folder.to_str() else {
        return Ok(None);
    };
    let account = &owner.0;
    let mut query = transaction.prepare(
        "SELECT s.conversation_id, c.document FROM engine_sessions s
         JOIN agent_chats c ON c.account = s.account AND c.kind = 'conversation' AND c.id = s.conversation_id
         WHERE s.account = ?1 AND s.engine = ?2 AND s.session_id = ?3 AND s.folder = ?4 LIMIT 2",
    )?;
    let candidates = query
        .query_map(
            [
                account.as_str(),
                &identity.engine,
                &identity.session,
                folder,
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )?
        .collect::<Result<Vec<_>, _>>()?;
    let [(conversation, document)] = candidates.as_slice() else {
        return Ok(None);
    };
    let Ok(chat) = serde_json::from_str::<Value>(document) else {
        return Ok(None);
    };
    if chat["spaceId"].as_str() != Some(owner.3.as_deref().unwrap_or("personal"))
        || chat["id"].as_str() != Some(conversation.as_str())
        || !chat["archivedAt"].is_null()
        || chat["remote"].as_bool() == Some(true)
    {
        return Ok(None);
    }
    let mut query = transaction.prepare(
        "SELECT document FROM agent_chat_messages
         WHERE account = ?1 AND conversation = ?2 ORDER BY seq DESC LIMIT 50",
    )?;
    let mut bytes = 0;
    let mut messages = Vec::new();
    let mut rows = query.query([account, conversation])?;
    while let Some(row) = rows.next()? {
        let document: String = row.get(0)?;
        let Ok(line) = serde_json::from_str::<Value>(&document) else {
            continue;
        };
        let Some(role @ ("user" | "assistant")) = line["role"].as_str() else {
            continue;
        };
        let Some(text) = line["content"].as_str() else {
            continue;
        };
        if text.trim().is_empty() {
            continue;
        }
        bytes += text.len();
        if bytes > 256 * 1024 {
            break;
        }
        messages.push(ChatLine {
            role: role.to_owned(),
            text: text.to_owned(),
        });
    }
    messages.reverse();
    Ok((!messages.is_empty()).then(|| TerminalChat {
        engine: identity.engine.clone(),
        session_id: identity.session.clone(),
        title: chat["title"]
            .as_str()
            .unwrap_or("Agent chat")
            .chars()
            .take(120)
            .collect(),
        messages,
    }))
}

#[tauri::command]
pub async fn project_terminal_chat<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    mode_scope: String,
    id: String,
) -> Result<Option<TerminalChat>, String> {
    person_window(&webview)?;
    let window = webview.label();
    let owner = ModeOwner::checked(window, &mode_scope).await?;
    let folder = mode_folder(window, &id, &owner)?;
    if folder.as_os_str().is_empty() {
        return Ok(None);
    }
    let path = folder.to_string_lossy();
    if owner.0.is_empty()
        || account_of_window(window).as_ref() != Some(&owner.0)
        || linked_path(&app, &owner.0, &path).await? != folder
    {
        return Err(ELSEWHERE.into());
    }
    let Some(identity) = foreground(&id, window, &folder).await? else {
        return Ok(None);
    };
    let db = app.state::<MistyRuntime>().environment.store();
    let chat = {
        let (owner, folder, identity) = (owner.clone(), folder.clone(), identity.clone());
        tokio::task::spawn_blocking(move || stored_chat(&db, &owner, &folder, &identity))
            .await
            .map_err(|_| "Couldn't open the saved chat.")?
            .map_err(|_| "Couldn't read the saved chat.")?
    };
    if chat.is_none() || foreground(&id, window, &folder).await?.as_ref() != Some(&identity) {
        return Ok(None);
    }
    if linked_path(&app, &owner.0, &path).await? != folder
        || mode_folder(window, &id, &owner)? != folder
        || account_of_window(window).as_ref() != Some(&owner.0)
    {
        return Err(ELSEWHERE.into());
    }
    Ok(chat)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn live_identity_requires_the_same_unblocked_pane_and_an_explicit_supported_resume() {
        let mut info = TerminalInfo {
            id: "pane".into(),
            account: None,
            window: "window".into(),
            folder: "/work".into(),
            seq: 3,
            created: false,
            running: true,
            title: Some("codex".into()),
            resume_command: None,
            agent: Some("codex".into()),
            state: AgentState::Idle,
            custom_label: None,
            cwd: None,
            session_id: None,
        };
        let read = |info: &TerminalInfo| identity(info, "pane", "window", Path::new("/work"));
        assert!(read(&info).is_none());
        info.resume_command = Some(vec!["codex".into(), "resume".into(), "id".into()]);
        assert_eq!(read(&info).unwrap().session, "id");
        assert!(identity(&info, "other", "window", Path::new("/work")).is_none());
        assert!(identity(&info, "pane", "window", Path::new("/other")).is_none());
        info.state = AgentState::Blocked;
        assert!(read(&info).is_none());
        info.state = AgentState::Working;
        info.agent = Some("claude".into());
        assert!(read(&info).is_none());
        info.agent = Some("codex".into());
        info.resume_command.as_mut().unwrap()[2] = "--last".into();
        assert!(read(&info).is_none());
    }

    #[test]
    fn the_stored_chat_must_be_unique_and_local_to_the_exact_account_space_folder_and_session() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::at(dir.path().join("test.db"));
        let connection = db.connect().unwrap();
        let owner = ModeOwner(
            "alice".into(),
            "profile".into(),
            "test-window".into(),
            Some("one".into()),
        );
        let save = |conversation: &str| {
            connection
                .execute(
                    "INSERT INTO agent_chats VALUES ('alice','conversation',?1,?2,0)",
                    [
                        conversation,
                        &json!({"id":conversation,"title":"Dev","spaceId":"one","remote":false})
                            .to_string(),
                    ],
                )
                .unwrap();
            connection.execute("INSERT INTO engine_sessions VALUES ('alice',?1,'claude','session','/project',0)", [conversation]).unwrap();
            for (seq, role) in ["user", "system", "assistant"].iter().enumerate() {
                let line =
                    json!({"role":role,"content":format!("line {seq}"),"reasoning":"private"});
                connection
                    .execute(
                        "INSERT INTO agent_chat_messages VALUES ('alice',?1,?2,?3,?4)",
                        rusqlite::params![
                            conversation,
                            seq,
                            format!("msg-{seq}"),
                            line.to_string()
                        ],
                    )
                    .unwrap();
            }
        };
        let read = |owner: &ModeOwner, folder: &str, session: &str| {
            stored_chat(
                &db,
                owner,
                Path::new(folder),
                &Identity {
                    engine: "claude".into(),
                    session: session.into(),
                },
            )
            .unwrap()
        };
        save("first");
        let chat = read(&owner, "/project", "session").unwrap();
        let projection = serde_json::to_value(&chat).unwrap();
        assert_eq!(projection["sessionId"], "session");
        assert!(projection.get("folder").is_none());
        assert!(projection.get("resumeCommand").is_none());
        assert_eq!(chat.messages.len(), 2);
        assert_eq!(chat.messages[0].text, "line 0");
        assert_eq!(chat.messages[1].text, "line 2");
        let mut other = owner.clone();
        other.3 = None;
        assert!(read(&other, "/project", "session").is_none());
        other.3 = Some("two".into());
        assert!(read(&other, "/project", "session").is_none());
        other = owner.clone();
        other.0 = "bob".into();
        assert!(read(&other, "/project", "session").is_none());
        assert!(read(&owner, "/other", "session").is_none());
        assert!(read(&owner, "/project", "another").is_none());
        save("duplicate");
        assert!(read(&owner, "/project", "session").is_none());
    }
}

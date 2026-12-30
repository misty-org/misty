//! The Build chats a workflow starts: which folder one works in, waiting for its answer, bringing the answer back to
//! where the work was asked for, and later messages from there for the same chat.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use super::requests::Trouble;
use super::{
    clip, linear, lines, same_name, slack, Happened, Inner, Trigger, Who, CLOCKS, TRY_FOR,
};
use crate::workflows::store::{new_id, now, parsed, text, Done};
use crate::workflows::Workflows;

/// A turn nobody works on any more for this long was lost, because the program stopped in the middle of it.
const QUIET: i64 = 5 * 60_000;
const MOST_TEXT: usize = 12_000;

/// A chat a workflow wants to start.
#[derive(Debug, Clone)]
pub struct ChatStart {
    pub id: String,
    pub title: String,
    /// Empty for the first agent that is signed in.
    pub agent: String,
    pub model: String,
    /// `ask` or `approved_ahead`. What outside text can start is never let off every question.
    pub mode: String,
    pub folder: String,
    /// The branch its own one starts from, or empty for what is checked out.
    pub base: String,
    pub branch: String,
    pub work: String,
    pub key: String,
    /// Where the words in `work` came from. They count as outside text in the chat's run.
    pub outside: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ChatMade {
    pub branch: String,
}

#[derive(Debug)]
pub enum NoStart {
    /// Trying again can't help.
    Never(String),
    Later(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnState {
    /// It waits for its turn, works, or waits for the person.
    Working,
    /// Nothing goes on in the chat.
    Quiet,
    Stopped,
}

/// A turn of a chat that is over, with the last thing its agent said.
#[derive(Debug, Clone)]
pub struct ChatEnded {
    pub chat: String,
    pub run: String,
    pub family: String,
    /// `done`, `failed` or `stopped`.
    pub state: String,
    pub answer: String,
    pub folder: String,
}

pub type Starting<'a> = Pin<Box<dyn Future<Output = Result<ChatMade, NoStart>> + Send + 'a>>;

struct Chat {
    id: String,
    folder: String,
    branch: String,
    title: String,
    started: bool,
    created_at: i64,
}

/// The same run and block always get the same chat, also when the run is taken up again.
fn chat_id(run: &str, key: &str) -> String {
    let hash = Sha256::digest(format!("{run}\n{key}"));
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    uuid::Builder::from_random_bytes(bytes)
        .into_uuid()
        .to_string()
}

fn branch_name(title: &str, id: &str) -> String {
    let words: String = title
        .to_lowercase()
        .chars()
        .map(|char| {
            if char.is_ascii_alphanumeric() {
                char
            } else {
                '-'
            }
        })
        .collect();
    let words: Vec<&str> = words
        .split('-')
        .filter(|word| !word.is_empty())
        .take(6)
        .collect();
    let slug: String = words.join("-").chars().take(40).collect();
    let end: String = id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        format!("misty-{end}")
    } else {
        format!("misty-{slug}-{end}")
    }
}

/// The folders whose rule fits what happened. The ones for everything else count only when no other rule fits.
fn fitting(rules: &Value, about: &Value) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut rest: Vec<String> = Vec::new();
    for rule in rules.as_array().into_iter().flatten() {
        let folder = rule["folder"].as_str().unwrap_or_default().trim();
        if folder.is_empty() {
            continue;
        }
        let wanted = lines(&rule["is"]);
        let is = |value: &Value| {
            value
                .as_str()
                .is_some_and(|value| wanted.iter().any(|each| same_name(each, value)))
        };
        let fits = match rule["when"].as_str().unwrap_or("any") {
            "channel" => is(&about["channel"]) || is(&about["placeName"]) || is(&about["place"]),
            "label" => about["labels"].as_array().into_iter().flatten().any(is),
            "project" => is(&about["project"]),
            "repository" => is(&about["repository"]),
            _ => {
                rest.push(folder.to_owned());
                continue;
            }
        };
        if fits {
            found.push(folder.to_owned());
        }
    }
    let mut folders = if found.is_empty() { rest } else { found };
    let mut seen = std::collections::HashSet::new();
    folders.retain(|folder| seen.insert(folder.clone()));
    folders
}

fn folder_name(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
}

impl Workflows {
    /// A chat's turn is over. The run that waits for it goes on, and what listens for finished chats hears it.
    pub fn chat_ended(&self, ended: &ChatEnded) {
        if let Err(why) = self.0.chat_ended(ended) {
            tracing::warn!(%why, "the end of a chat couldn't be passed on");
        }
    }

    /// Whether any workflow cares about this chat, so its answer needn't be read for nothing.
    pub fn follows(&self, chat: &str) -> bool {
        self.0
            .store
            .rows(
                "SELECT 1 FROM event_chats WHERE id = ?1 UNION ALL
                 SELECT 1 FROM triggers WHERE kind = 'chat_trigger' LIMIT 1",
                [chat],
                |_| Ok(()),
            )
            .is_ok_and(|found| !found.is_empty())
    }
}

impl Inner {
    fn chat_of(&self, run: &str, key: &str) -> Done<Option<Chat>> {
        self.store
            .db()
            .query_row(
                "SELECT id, folder, branch, title, started, created_at FROM event_chats WHERE run_id = ?1 AND key = ?2",
                params![run, key],
                |row| {
                    Ok(Chat {
                        id: row.get(0)?,
                        folder: row.get(1)?,
                        branch: row.get(2)?,
                        title: row.get(3)?,
                        started: row.get(4)?,
                        created_at: row.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(text)
    }

    /// Lets an agent work in a folder, in a chat of its own, and answers with what it said at the end.
    pub(crate) async fn work_in_chat(self: &Arc<Self>, run: &str, asked: &Value) -> Done<Value> {
        let said = |name: &str| asked[name].as_str().unwrap_or_default().trim();
        let key = said("key");
        let chat = match self.chat_of(run, key)? {
            Some(chat) => chat,
            None => self.new_chat(run, key, asked).await?,
        };
        if !chat.started {
            self.start_chat(run, &chat, asked).await?;
        }
        let (state, answer) = self.first_answer(&chat.id).await?;
        if state != "done" {
            return Err(if answer.is_empty() {
                "The chat didn't finish.".into()
            } else {
                answer
            });
        }
        let chat = self.chat_of(run, key)?.unwrap_or(chat);
        Ok(
            json!({ "chat": chat.id, "answer": answer, "folder": chat.folder, "branch": chat.branch }),
        )
    }

    /// Picks the folder and writes the chat down, before anything starts.
    async fn new_chat(self: &Arc<Self>, run: &str, key: &str, asked: &Value) -> Done<Chat> {
        let (workflow, depth): (String, i64) = self
            .store
            .db()
            .query_row(
                "SELECT workflow_id, depth FROM runs WHERE id = ?1",
                [run],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(text)?;
        let event: Option<(String, String, String)> = self
            .store
            .db()
            .query_row(
                "SELECT block_id, about, title FROM events WHERE run_id = ?1",
                [run],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(text)?;
        let (block, about, happened) = event.unwrap_or_default();
        let mut about = parsed(&about);
        if !about.is_object() {
            about = json!({});
        }
        if about["title"].is_null() {
            about["title"] = json!(happened);
        }
        self.remember_place(&about)?;
        let folder = self
            .choose_folder(run, key, &asked["folders"], &workflow, &block, &about)
            .await?;
        let id = chat_id(run, key);
        let title = match asked["title"].as_str().map(str::trim).unwrap_or_default() {
            "" if happened.is_empty() => "Automation".to_owned(),
            "" => clip(&happened, 80),
            title => clip(title, 80),
        };
        let chat = Chat {
            branch: branch_name(&title, &id),
            id,
            folder,
            title,
            started: false,
            created_at: now(),
        };
        self.store.run(
            "INSERT OR IGNORE INTO event_chats (id, run_id, key, workflow_id, block_id, depth, about, folder, branch,
                                                title, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                chat.id,
                run,
                key,
                workflow,
                block,
                depth,
                about.to_string(),
                chat.folder,
                chat.branch,
                chat.title,
                chat.created_at
            ],
        )?;
        Ok(chat)
    }

    /// Starts it, and tries again for half an hour when it can't start yet. Once it started it is never begun anew.
    async fn start_chat(self: &Arc<Self>, run: &str, chat: &Chat, asked: &Value) -> Done<()> {
        let said = |name: &str| asked[name].as_str().unwrap_or_default().trim().to_owned();
        let about: String = self
            .store
            .rows(
                "SELECT about FROM event_chats WHERE id = ?1",
                [&chat.id],
                |row| row.get(0),
            )?
            .pop()
            .unwrap_or_default();
        let about = parsed(&about);
        let family = self.outside.turn_family(&chat.id, &said("key"));
        self.store.run(
            "INSERT OR IGNORE INTO event_turns (chat, family, first, given_at) VALUES (?1, ?2, 1, ?3)",
            params![chat.id, family, now()],
        )?;
        let mode = match said("mode").as_str() {
            "approved_ahead" => "approved_ahead",
            _ => "ask",
        };
        let start = ChatStart {
            id: chat.id.clone(),
            title: chat.title.clone(),
            agent: said("agent"),
            model: said("model"),
            mode: mode.to_owned(),
            folder: chat.folder.clone(),
            base: said("base"),
            branch: chat.branch.clone(),
            work: said("prompt"),
            key: said("key"),
            outside: vec![origin(&about)],
        };
        for attempt in 0_u32.. {
            let why = match self.outside.start_chat(start.clone()).await {
                Ok(made) => {
                    self.store.run(
                        "UPDATE event_chats SET started = 1, branch = ?2 WHERE id = ?1",
                        params![chat.id, made.branch],
                    )?;
                    self.store.run(
                        "UPDATE event_turns SET given_at = ?2 WHERE chat = ?1 AND first = 1 AND ended_at IS NULL",
                        params![chat.id, now()],
                    )?;
                    self.tell_run(run);
                    return Ok(());
                }
                Err(NoStart::Never(why)) => why,
                Err(NoStart::Later(why)) => {
                    let wait = (30_000_i64 << attempt.min(5)).min(10 * 60_000);
                    if now() + wait - chat.created_at <= TRY_FOR {
                        tokio::time::sleep(Duration::from_millis(wait as u64)).await;
                        continue;
                    }
                    // It never worked, so the person can still run it from what was missed.
                    self.store.run(
                        "UPDATE events SET state = 'missed', why = ?2, run_id = NULL WHERE run_id = ?1",
                        params![run, why],
                    )?;
                    self.tell_changed("missed");
                    why
                }
            };
            self.store
                .run("DELETE FROM event_turns WHERE chat = ?1", [&chat.id])?;
            self.store
                .run("DELETE FROM event_chats WHERE id = ?1", [&chat.id])?;
            return Err(why);
        }
        Ok(())
    }

    /// Waits for the end of the chat's first turn. It can have ended while Misty was closed.
    async fn first_answer(&self, chat: &str) -> Done<(String, String)> {
        loop {
            let ended = self.triggers.turns.notified();
            tokio::pin!(ended);
            ended.as_mut().enable();
            let found: Option<(Option<String>, Option<String>)> = self
                .store
                .db()
                .query_row(
                    "SELECT state, answer FROM event_turns WHERE chat = ?1 AND first = 1",
                    [chat],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(text)?;
            match found {
                None => return Err("Its chat is gone.".into()),
                Some((Some(state), answer)) => return Ok((state, answer.unwrap_or_default())),
                Some((None, _)) => {}
            }
            let _ = tokio::time::timeout(Duration::from_secs(30), ended).await;
        }
    }

    // Folders

    /// The one folder the rules give. When none fits or several do, the person says which, here or where it was asked.
    async fn choose_folder(
        self: &Arc<Self>,
        run: &str,
        key: &str,
        rules: &Value,
        workflow: &str,
        block: &str,
        about: &Value,
    ) -> Done<String> {
        let mut folders = fitting(rules, about);
        if folders.len() == 1 {
            return Ok(folders.remove(0));
        }
        // The ones the automation names. Only these may be named where others read along.
        let mut named = folders.len();
        if folders.is_empty() {
            let mut seen = std::collections::HashSet::new();
            for rule in rules.as_array().into_iter().flatten() {
                folders.extend(rule["folder"].as_str().map(str::to_owned));
            }
            folders.retain(|folder| !folder.trim().is_empty() && seen.insert(folder.clone()));
            named = folders.len();
            for open in self.outside.folders().as_array().into_iter().flatten() {
                folders.extend(open["path"].as_str().map(str::to_owned));
            }
            seen.clear();
            folders.retain(|folder| !folder.trim().is_empty() && seen.insert(folder.clone()));
        }
        if folders.is_empty() {
            return Err(
                "No folder is open in Misty on this computer. Open one in Build first.".into(),
            );
        }
        folders.truncate(30);
        let named = &folders[..named.min(folders.len())];
        let key = format!("{key}:folder");
        let title = about["title"].as_str().unwrap_or_default();
        let options: Vec<Value> = folders
            .iter()
            .map(|path| json!({ "path": path, "name": folder_name(path) }))
            .collect();
        let question = json!({
            "kind": "folder", "message": "Which folder should the agent work in?", "display": title, "folders": options,
        });
        let asked = self.store.run(
            "INSERT OR IGNORE INTO folder_asks (run_id, key, workflow_id, block_id, about, folders)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                run,
                key,
                workflow,
                block,
                about.to_string(),
                json!(named).to_string()
            ],
        )?;
        if asked > 0 && !named.is_empty() && self.replies_in(about)? {
            let mut words = "Which folder should I work in? Answer with its number.".to_owned();
            for (at, folder) in named.iter().enumerate() {
                words.push_str(&format!("\n{}. {}", at + 1, folder_name(folder)));
            }
            let (inner, about) = (self.clone(), about.clone());
            self.runtime.spawn(async move {
                // The question is in Misty either way.
                if let Err(trouble) = inner.write_there(&about, &words).await {
                    tracing::debug!(why = %trouble.words(), "the question for a folder wasn't posted");
                }
            });
        }
        if asked > 0 {
            self.outside
                .notify("Which folder should the agent work in?", title);
        }
        let answer = self.ask_person(run, &key, &question).await;
        self.store.run(
            "DELETE FROM folder_asks WHERE run_id = ?1 AND key = ?2",
            params![run, key],
        )?;
        let answer = answer?;
        let chosen = answer["folder"].as_str().unwrap_or_default();
        folders
            .into_iter()
            .find(|folder| folder == chosen)
            .ok_or_else(|| "No folder was chosen.".into())
    }

    /// Takes the number someone wrote as the answer to which folder. False when nothing was asked there.
    pub(super) fn pick_folder(&self, trigger: &Trigger, thread: &str, text: &str) -> Done<bool> {
        let asks = self.store.rows(
            "SELECT run_id, key, folders FROM folder_asks
             WHERE workflow_id = ?1 AND block_id = ?2 AND json_extract(about, '$.thread') = ?3
               AND run_id IN (SELECT id FROM runs WHERE ended_at IS NULL)",
            params![trigger.workflow, trigger.block, thread],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )?;
        for (run, key, folders) in asks {
            let folders = parsed(&folders);
            let folders: Vec<&str> = folders
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let word = text.trim().trim_end_matches('.');
            let chosen = match word.parse::<usize>() {
                Ok(number) => number.checked_sub(1).and_then(|at| folders.get(at)),
                Err(_) => folders
                    .iter()
                    .find(|folder| same_name(folder_name(folder), word)),
            };
            if let Some(folder) = chosen {
                return Ok(self.answer(&run, &key, json!({ "folder": folder })).is_ok());
            }
        }
        Ok(false)
    }

    // Threads

    /// Where this block's chats and open questions are, the newest first.
    pub(super) fn threads_of(&self, trigger: &Trigger, most: usize) -> Done<Vec<String>> {
        let found = self.store.rows(
            "SELECT json_extract(about, '$.thread') AS thread, created_at AS at FROM event_chats
              WHERE workflow_id = ?1 AND block_id = ?2 AND thread IS NOT NULL
             UNION ALL
             SELECT json_extract(about, '$.thread') AS thread, 9e15 AS at FROM folder_asks
              WHERE workflow_id = ?1 AND block_id = ?2 AND thread IS NOT NULL
                AND run_id IN (SELECT id FROM runs WHERE ended_at IS NULL)
             ORDER BY at DESC LIMIT ?3",
            params![trigger.workflow, trigger.block, most as i64],
            |row| row.get::<_, String>(0),
        )?;
        let mut seen = std::collections::HashSet::new();
        Ok(found
            .into_iter()
            .filter(|thread| seen.insert(thread.clone()))
            .collect())
    }

    /// The chat this block started for a thread, and where that is.
    pub(super) fn chat_in(&self, trigger: &Trigger, thread: &str) -> Done<Option<(String, Value)>> {
        let found = self.store.rows(
            "SELECT id, about FROM event_chats
             WHERE workflow_id = ?1 AND block_id = ?2 AND json_extract(about, '$.thread') = ?3
             ORDER BY created_at DESC LIMIT 1",
            params![trigger.workflow, trigger.block, thread],
            |row| Ok((row.get::<_, String>(0)?, parsed(&row.get::<_, String>(1)?))),
        )?;
        Ok(found.into_iter().next())
    }

    /// Whether a run or a chat of this workflow worked at that time.
    pub(super) fn worked_at(&self, workflow: &str, at: i64) -> Done<bool> {
        let found = self.store.rows(
            "SELECT 1 FROM runs WHERE workflow_id = ?1 AND status != 'waiting' AND started_at <= ?2 + ?3
                AND coalesce(ended_at, ?2) >= ?2 - ?3
             UNION ALL
             SELECT 1 FROM event_chats JOIN event_turns ON chat = id WHERE workflow_id = ?1 AND given_at <= ?2 + ?3
                AND coalesce(ended_at, ?2) >= ?2 - ?3
             LIMIT 1",
            params![workflow, at, CLOCKS],
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    pub(super) fn posted(&self, account: &str, id: &str) -> Done<bool> {
        let found = self.store.rows(
            "SELECT 1 FROM own_posts WHERE account = ?1 AND id = ?2",
            params![account, id],
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// Gives a message from a thread to the chat that works on it.
    pub(super) fn steer(&self, chat: &str, key: &str, message: &Value, about: &Value) -> Done<()> {
        let family = self.outside.turn_family(chat, key);
        self.store.run(
            "INSERT OR IGNORE INTO event_turns (chat, family, first, given_at) VALUES (?1, ?2, 0, ?3)",
            params![chat, family, now()],
        )?;
        let facts = format!(
            "{} wrote in {}:\n\n{}",
            message["author"].as_str().unwrap_or("Someone"),
            about["placeName"].as_str().unwrap_or("the same place"),
            message["text"].as_str().unwrap_or_default(),
        );
        if let Err(why) = self.outside.steer_chat(chat, key, &facts, &[origin(about)]) {
            self.store.run(
                "DELETE FROM event_turns WHERE chat = ?1 AND family = ?2 AND ended_at IS NULL",
                params![chat, family],
            )?;
            return Err(why);
        }
        Ok(())
    }

    // Ends

    fn chat_ended(self: &Arc<Self>, ended: &ChatEnded) -> Done<()> {
        if self.end_turn(&ended.chat, &ended.family, &ended.state, &ended.answer)?
            && ended.state == "done"
        {
            self.bring_back(&ended.chat, &ended.answer)?;
        }
        if ended.state == "stopped" || ended.chat.starts_with("page:") {
            return Ok(());
        }
        for trigger in self.store.triggers("kind = 'chat_trigger'", [])? {
            let folder = trigger.text("folder").trim_end_matches('/');
            let inside = folder.is_empty()
                || ended.folder == folder
                || ended
                    .folder
                    .strip_prefix(folder)
                    .is_some_and(|rest| rest.starts_with('/'));
            if !inside || !(matches!(trigger.event(), "" | "any") || trigger.event() == ended.state)
            {
                continue;
            }
            let name = folder_name(&ended.folder).to_owned();
            let event = Happened {
                key: format!("chat:{}", ended.run),
                at: now(),
                title: format!("A chat in {name} finished"),
                who: Who::Owner,
                output: json!({
                    "event": "finished", "chat": ended.chat, "state": ended.state, "folder": ended.folder,
                    "answer": clip(&ended.answer, 40_000),
                }),
                about: json!({ "project": name }),
                chat: None,
            };
            self.happened(&trigger, vec![event])?;
        }
        Ok(())
    }

    /// Keeps how a turn ended, once. False when it isn't one an automation gave.
    fn end_turn(&self, chat: &str, family: &str, state: &str, answer: &str) -> Done<bool> {
        let answer = match (state, answer.trim()) {
            ("stopped", _) => "The chat was stopped.",
            (_, answer) => answer,
        };
        let ended = self.store.run(
            "UPDATE event_turns SET ended_at = ?3, state = ?4, answer = ?5
             WHERE chat = ?1 AND family = ?2 AND ended_at IS NULL",
            params![chat, family, now(), state, answer],
        )?;
        if ended > 0 {
            self.triggers.turns.notify_waiters();
        }
        Ok(ended > 0)
    }

    /// Finds the turns that will never say that they ended, so nothing waits for them for ever.
    pub(super) fn look_at_turns(&self) -> Done<()> {
        let open = self.store.rows(
            "SELECT chat, family, quiet_since FROM event_turns JOIN event_chats ON id = chat
             WHERE ended_at IS NULL AND started = 1",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                ))
            },
        )?;
        for (chat, family, quiet) in open {
            let quiet = match (self.outside.turn_state(&chat, &family), quiet) {
                (TurnState::Stopped, _) => {
                    self.end_turn(&chat, &family, "stopped", "")?;
                    continue;
                }
                (TurnState::Quiet, Some(since)) if now() - since > QUIET => {
                    let why =
                        "Misty stopped while the agent worked. Open the chat to go on with it.";
                    self.end_turn(&chat, &family, "failed", why)?;
                    continue;
                }
                (TurnState::Quiet, since) => Some(since.unwrap_or_else(now)),
                (TurnState::Working, _) => None,
            };
            self.store.run(
                "UPDATE event_turns SET quiet_since = ?3 WHERE chat = ?1 AND family = ?2",
                params![chat, family, quiet],
            )?;
        }
        Ok(())
    }

    // Answers

    /// Sends an answer to where the work was asked for when the person allowed that there. Otherwise it waits for them.
    fn bring_back(self: &Arc<Self>, chat: &str, answer: &str) -> Done<()> {
        let found = self.store.rows(
            "SELECT workflow_id, title, about FROM event_chats WHERE id = ?1",
            [chat],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )?;
        let Some((workflow, title, about)) = found.into_iter().next() else {
            return Ok(());
        };
        let place = parsed(&about);
        if answer.trim().is_empty() || !has_thread(&place) {
            return Ok(());
        }
        let sends = self.replies_in(&place)?;
        let id = new_id();
        self.store.run(
            "INSERT INTO drafts (id, chat, workflow_id, title, about, body, state, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                id,
                chat,
                workflow,
                title,
                about,
                clip(answer.trim(), MOST_TEXT),
                if sends { "sending" } else { "waiting" },
                now()
            ],
        )?;
        self.tell_changed("drafts");
        if !sends {
            self.outside.notify("An answer waits for you", &title);
        }
        if sends {
            let inner = self.clone();
            self.runtime.spawn(async move {
                let _ = inner.post(&id).await;
            });
        }
        Ok(())
    }

    /// Posts a draft that is being sent. One that doesn't get there waits for the person, with the reason.
    async fn post(&self, id: &str) -> Done<()> {
        let found = self.store.rows(
            "SELECT about, body FROM drafts WHERE id = ?1 AND state = 'sending'",
            [id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )?;
        let Some((about, body)) = found.into_iter().next() else {
            return Err("That answer is gone.".into());
        };
        let sent = self
            .write_there(&parsed(&about), &body)
            .await
            .map_err(Trouble::words);
        let (state, why) = match &sent {
            Ok(()) => ("sent", None),
            Err(why) => ("waiting", Some(why.as_str())),
        };
        self.store.run(
            "UPDATE drafts SET state = ?2, why = ?3 WHERE id = ?1",
            params![id, state, why],
        )?;
        self.tell_changed("drafts");
        sent
    }

    /// Sends an answer the person looked at, with the words they left in it.
    pub(crate) async fn send_draft(&self, asked: &Value) -> Done<()> {
        let id = asked["id"].as_str().unwrap_or_default();
        let body = asked["text"]
            .as_str()
            .map(str::trim)
            .filter(|body| !body.is_empty());
        let taken = self.store.run(
            "UPDATE drafts SET state = 'sending', body = coalesce(?2, body) WHERE id = ?1 AND state = 'waiting'",
            params![id, body.map(|body| clip(body, MOST_TEXT))],
        )?;
        if taken == 0 {
            return Err("That answer doesn't wait any more.".into());
        }
        self.post(id).await
    }

    /// Whether an answer that was being sent got there isn't known after a restart, so the person looks.
    pub(crate) fn take_up_drafts(&self) -> Done<()> {
        self.store
            .run(
                "UPDATE drafts SET state = 'waiting',
                        why = 'Misty stopped while it was sent. Look there before you send it again.'
                 WHERE state = 'sending'",
                [],
            )
            .map(drop)
    }

    async fn write_there(&self, about: &Value, words: &str) -> Result<(), Trouble> {
        let said = |name: &str| about[name].as_str().unwrap_or_default();
        match said("service") {
            "slack" => slack::write(self, said("account"), said("thread"), words).await,
            "linear" => linear::write(self, said("account"), said("thread"), words).await,
            _ => Err(Trouble::Failed("Misty can't answer there.".into())),
        }
    }

    pub(super) fn draft_list(&self) -> Done<Value> {
        let rows = self.store.rows(
            "SELECT drafts.id, chat, workflow_id, title, about, drafts.body, why, at,
                    (SELECT name FROM workflows WHERE id = workflow_id)
             FROM drafts WHERE state = 'waiting' ORDER BY at DESC LIMIT 200",
            [],
            |row| {
                let about = parsed(&row.get::<_, String>(4)?);
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "chat": row.get::<_, String>(1)?,
                    "workflowId": row.get::<_, String>(2)?,
                    "title": row.get::<_, String>(3)?,
                    "text": row.get::<_, String>(5)?,
                    "why": row.get::<_, Option<String>>(6)?,
                    "at": row.get::<_, i64>(7)?,
                    "workflowName": row.get::<_, Option<String>>(8)?,
                    "account": about["account"],
                    "place": about["place"],
                    "placeName": about["placeName"],
                    "url": about["url"],
                }))
            },
        )?;
        Ok(json!(rows))
    }

    pub(super) fn move_draft(&self, id: &str, from: &str, to: &str) -> Done<()> {
        self.store.run(
            "UPDATE drafts SET state = ?3 WHERE id = ?1 AND state = ?2",
            params![id, from, to],
        )?;
        self.tell_changed("drafts");
        Ok(())
    }

    // Where agents may answer by themselves

    fn remember_place(&self, about: &Value) -> Done<()> {
        if !has_thread(about) {
            return Ok(());
        }
        self.store.run(
            "INSERT INTO places (account, place, service, name) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, place) DO UPDATE SET name = ?4",
            params![
                about["account"].as_str(),
                about["place"].as_str(),
                about["service"].as_str(),
                about["placeName"].as_str().or(about["place"].as_str()),
            ],
        )?;
        self.tell_changed("places");
        Ok(())
    }

    fn replies_in(&self, about: &Value) -> Done<bool> {
        let found = self.store.rows(
            "SELECT 1 FROM places WHERE account = ?1 AND place = ?2 AND replies = 1",
            params![about["account"].as_str(), about["place"].as_str()],
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    pub(super) fn place_list(&self) -> Done<Value> {
        let rows = self.store.rows(
            "SELECT account, place, places.service, places.name, replies, accounts.name FROM places
             JOIN accounts ON accounts.id = account ORDER BY places.service, places.name",
            [],
            |row| {
                Ok(json!({
                    "account": row.get::<_, String>(0)?,
                    "place": row.get::<_, String>(1)?,
                    "service": row.get::<_, String>(2)?,
                    "name": row.get::<_, String>(3)?,
                    "replies": row.get::<_, bool>(4)?,
                    "accountName": row.get::<_, String>(5)?,
                }))
            },
        )?;
        Ok(json!(rows))
    }

    pub(super) fn set_place(&self, asked: &Value) -> Done<()> {
        let set = self.store.run(
            "UPDATE places SET replies = ?3 WHERE account = ?1 AND place = ?2",
            params![
                asked["account"].as_str(),
                asked["place"].as_str(),
                asked["replies"] == true
            ],
        )?;
        self.tell_changed("places");
        if set == 0 {
            return Err("Misty doesn't know that place any more.".into());
        }
        Ok(())
    }
}

fn has_thread(about: &Value) -> bool {
    matches!(about["service"].as_str(), Some("slack" | "linear"))
        && about["thread"].is_string()
        && about["place"].is_string()
}

/// Where a chat's words came from, for the person who is asked whether it may go on.
fn origin(about: &Value) -> String {
    let service = match about["service"].as_str() {
        Some("slack") => "Slack",
        Some("linear") => "Linear",
        Some("github") => "GitHub",
        Some("sentry") => "Sentry",
        Some("finished") => "Another chat",
        _ => "An automation",
    };
    match about["placeName"].as_str().or(about["repository"].as_str()) {
        Some(place) => format!("{service}, {place}"),
        None => service.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_that_fits_wins_over_the_one_for_the_rest() {
        let rules = json!([
            { "folder": "/a", "when": "any" },
            { "folder": "/b", "when": "channel", "is": "#dev, ops" },
            { "folder": "/c", "when": "label", "is": "bug" },
        ]);
        assert_eq!(fitting(&rules, &json!({ "placeName": "#dev" })), ["/b"]);
        assert_eq!(fitting(&rules, &json!({ "placeName": "#sales" })), ["/a"]);
        assert_eq!(
            fitting(&rules, &json!({ "channel": "ops", "labels": ["Bug"] })),
            ["/b", "/c"]
        );
        assert!(fitting(
            &json!([{ "folder": "/b", "when": "project", "is": "x" }]),
            &json!({})
        )
        .is_empty());
    }

    #[test]
    fn a_run_always_gets_the_same_chat() {
        assert_eq!(chat_id("r", "k"), chat_id("r", "k"));
        assert_ne!(chat_id("r", "k"), chat_id("r", "l"));
        assert_eq!(
            branch_name("Fix: the Login!", "ab-cd1234567"),
            "misty-fix-the-login-abcd1234"
        );
        assert_eq!(branch_name("修复", "abcdefgh1"), "misty-abcdefgh");
    }
}

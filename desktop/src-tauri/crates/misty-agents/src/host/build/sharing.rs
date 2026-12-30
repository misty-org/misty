//! Letting chosen people of one Space work in a chat that runs on its own computer.
//!
//! This computer keeps its own list of who may, and the server keeps another. Both have to agree on every action, so
//! the server can take a right away but never give one. What others do comes from the server one action at a time and
//! never reaches further than the chat's own computer: everything else the agent does for them asks the owner.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use rusqlite::{params, OptionalExtension as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{oneshot, Notify};

use super::{machines, now, own_family, text, Caller, OwnTurn, RemoteControl, TurnEnd};
use crate::host::remote::realtime::Failure;
use crate::host::runs::wakes::{WakeKind, WakeSources};

const TABLES: &str = "CREATE TABLE IF NOT EXISTS build_shared (
    account TEXT NOT NULL, conversation TEXT NOT NULL, space_id TEXT NOT NULL, people TEXT NOT NULL,
    spoke INTEGER NOT NULL DEFAULT 0, left_machine INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (account, conversation));
CREATE TABLE IF NOT EXISTS build_shared_actions (
    account TEXT NOT NULL, conversation TEXT NOT NULL, id TEXT NOT NULL, user_id TEXT NOT NULL, family TEXT NOT NULL,
    state TEXT NOT NULL, reason TEXT NOT NULL DEFAULT '', turn_id TEXT NOT NULL DEFAULT '',
    told INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL, PRIMARY KEY (account, conversation, id));";

const LOOK_AGAIN: Duration = Duration::from_secs(60);
/// A page asks for many files at once. Its reader is looked up once for all of them.
const READER_KNOWN_FOR: Duration = Duration::from_secs(10);
const PREVIEW_WAIT: Duration = Duration::from_secs(25);
const MOST_PREVIEW_BYTES: usize = 6 << 20;
const KEEP_ACTIONS_SECS: i64 = 30 * 24 * 3600;
const PREVIEW_ANSWER_HEADERS: [&str; 15] = [
    "content-type",
    "content-encoding",
    "content-language",
    "content-disposition",
    "content-range",
    "content-security-policy",
    "accept-ranges",
    "cache-control",
    "etag",
    "expires",
    "last-modified",
    "location",
    "retry-after",
    "set-cookie",
    "vary",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Level {
    Read,
    Work,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Person {
    user_id: String,
    #[serde(default)]
    username: String,
    level: Level,
}

struct Shared {
    people: Vec<Person>,
    spoke: bool,
}

/// What a person who isn't the owner said to a command that waits for a yes.
pub(crate) struct Said {
    pub allows: bool,
    pub name: String,
}

struct Question {
    conversation: String,
    summary: String,
    details: String,
    asked_at: i64,
    answer: oneshot::Sender<Said>,
}

#[derive(Default)]
pub(crate) struct Sharing {
    look: Arc<Notify>,
    /// By the question's ID. Only commands inside a chat's own computer are ever put here.
    questions: Mutex<HashMap<String, Question>>,
    /// What the server was last told about each chat, so it hears only of changes.
    live: Mutex<HashMap<String, String>>,
    readers: Mutex<HashMap<String, (Instant, Vec<Person>)>>,
    pub(super) doors: super::shared_preview::Doors,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A question the people who work in the chat can answer too, for as long as the agent waits.
pub(crate) struct Offered {
    control: Arc<RemoteControl>,
    id: String,
    pub(crate) answer: oneshot::Receiver<Said>,
}

impl Drop for Offered {
    fn drop(&mut self) {
        let sharing = &self.control.build.sharing;
        lock(&sharing.questions).remove(&self.id);
        sharing.look.notify_one();
    }
}

impl Sharing {
    pub(super) fn look_again(&self) {
        self.look.notify_one();
    }
}

enum NotDone {
    /// The server or the agent couldn't be reached. The action stays where it is.
    Later(String),
    Refused(String),
}

impl From<String> for NotDone {
    fn from(why: String) -> Self {
        Self::Later(why)
    }
}

fn refused(why: impl Into<String>) -> NotDone {
    NotDone::Refused(why.into())
}

pub(super) fn encoded(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

fn shared(control: &RemoteControl, conversation: &str) -> Result<Option<Shared>, String> {
    let db = control.build.open(TABLES)?;
    let row = db
        .query_row(
            "SELECT people, spoke FROM build_shared WHERE account = ?1 AND conversation = ?2 AND left_machine = 0",
            params![control.account_id(), conversation],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    row.map(|(people, spoke)| {
        Ok(Shared {
            people: serde_json::from_str(&people).map_err(|error| error.to_string())?,
            spoke,
        })
    })
    .transpose()
}

fn save(
    control: &RemoteControl,
    conversation: &str,
    space: &str,
    people: &[Person],
) -> Result<(), String> {
    let db = control.build.open(TABLES)?;
    let account = control.account_id();
    if people.is_empty() {
        db.execute(
            "DELETE FROM build_shared WHERE account = ?1 AND conversation = ?2",
            params![account, conversation],
        )
    } else {
        db.execute(
            "INSERT INTO build_shared (account, conversation, space_id, people) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, conversation) DO UPDATE SET space_id = ?3, people = ?4, left_machine = 0",
            params![
                account,
                conversation,
                space,
                serde_json::to_string(people).map_err(|error| error.to_string())?
            ],
        )
    }
    .map_err(|error| error.to_string())?;
    lock(&control.build.sharing.readers).remove(conversation);
    Ok(())
}

/// Those both lists hold, with the lower of the two rights.
fn both(own: &[Person], other: &[Person]) -> Vec<Person> {
    own.iter()
        .filter_map(|person| {
            let there = other.iter().find(|there| there.user_id == person.user_id)?;
            let level = if person.level == Level::Work && there.level == Level::Work {
                Level::Work
            } else {
                Level::Read
            };
            Some(Person {
                level,
                ..there.clone()
            })
        })
        .collect()
}

fn people_of(state: &Value) -> Vec<Person> {
    state["viewers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|person| serde_json::from_value(person.clone()).ok())
        .collect()
}

fn share_path(conversation: &str) -> String {
    format!("/me/build-chats/{}/share", encoded(conversation))
}

/// Who may do something in the chat right now. The server is asked, and it can only take people off this list.
async fn people_now(
    control: &Arc<RemoteControl>,
    conversation: &str,
    fresh: bool,
) -> Result<Vec<Person>, NotDone> {
    if !control.build.machines.has(conversation) {
        return Err(refused("This chat no longer has a computer of its own."));
    }
    let Some(own) = shared(control, conversation)? else {
        return Err(refused("This chat isn't shared with you any more."));
    };
    if !fresh {
        if let Some((at, people)) = lock(&control.build.sharing.readers).get(conversation) {
            if at.elapsed() < READER_KNOWN_FOR {
                return Ok(both(&own.people, people));
            }
        }
    }
    let there = match control.realtime.get(&share_path(conversation)).await {
        Ok(state) => people_of(&state),
        Err(error) if matches!(error.status(), Some(403 | 404)) => Vec::new(),
        Err(error) => return Err(NotDone::Later(error.to_string())),
    };
    lock(&control.build.sharing.readers)
        .insert(conversation.to_owned(), (Instant::now(), there.clone()));
    Ok(both(&own.people, &there))
}

async fn person_now(
    control: &Arc<RemoteControl>,
    conversation: &str,
    user: &str,
    needs: Level,
    fresh: bool,
) -> Result<Person, NotDone> {
    let person = people_now(control, conversation, fresh)
        .await?
        .into_iter()
        .find(|person| person.user_id == user)
        .ok_or_else(|| refused("This chat isn't shared with you any more."))?;
    if needs == Level::Work && person.level != Level::Work {
        return Err(refused("You can only read this chat."));
    }
    Ok(person)
}

pub(super) async fn handle(
    control: &Arc<RemoteControl>,
    asked: Value,
    caller: Caller,
) -> Result<Value, String> {
    match text(&asked, "ask")? {
        "get" => {
            let conversation = text(&asked, "conversation")?;
            Ok(json!({ "in_machine": control.build.machines.has(conversation) }))
        }
        "set" => set(control, &asked).await,
        // Only someone at this computer can use an address of this computer.
        "open_preview" => {
            caller.only_here()?;
            super::shared_preview::open(
                control,
                text(&asked, "conversation")?,
                text(&asked, "preview_id")?,
            )
            .await
        }
        _ => Err("This version of Misty doesn't know that.".into()),
    }
}

/// The owner chooses the people of a chat that runs on its own computer. An empty list ends it.
async fn set(control: &Arc<RemoteControl>, asked: &Value) -> Result<Value, String> {
    let conversation = text(asked, "conversation")?;
    let people: Vec<Person> = serde_json::from_value(asked["people"].clone())
        .map_err(|_| "Choose who it is shared with.".to_owned())?;
    let in_machine = control.build.machines.has(conversation);
    if !in_machine && people.iter().any(|person| person.level == Level::Work) {
        return Err("People can work only in a chat that has its own computer.".into());
    }
    let before = shared(control, conversation)?.map_or_else(Vec::new, |shared| shared.people);
    if people.is_empty() {
        // It ends here at once, whether or not the server can be reached.
        save(control, conversation, "", &[])?;
        let ended = control.realtime.delete(&share_path(conversation)).await;
        close_questions(control, conversation);
        return match ended {
            Ok(_) => Ok(
                json!({ "session_id": conversation, "shared": false, "viewers": [], "in_machine": in_machine }),
            ),
            Err(error) if error.status() == Some(404) => Ok(
                json!({ "session_id": conversation, "shared": false, "viewers": [], "in_machine": in_machine }),
            ),
            Err(error) => Err(error.to_string()),
        };
    }
    let space = text(asked, "space_id")?;
    // Whoever loses a right loses it before the server is asked.
    let kept = if in_machine {
        both(&before, &people)
    } else {
        Vec::new()
    };
    save(control, conversation, space, &kept)?;
    let state = control
        .realtime
        .put(
            &share_path(conversation),
            json!({ "space_id": space, "people": people, "in_machine": in_machine }),
        )
        .await
        .map_err(|error| error.to_string())?;
    if in_machine {
        save(
            control,
            conversation,
            space,
            &both(&people, &people_of(&state)),
        )?;
    }
    lock(&control.build.sharing.live).remove(conversation);
    control.build.sharing.look_again();
    Ok(state)
}

fn close_questions(control: &RemoteControl, conversation: &str) {
    lock(&control.build.sharing.questions)
        .retain(|_, question| question.conversation != conversation);
    lock(&control.build.sharing.live).remove(conversation);
}

/// Goes on with what was under way when the program last stopped.
pub(super) fn keep(control: &Arc<RemoteControl>) {
    let (look, control) = (control.build.sharing.look.clone(), Arc::downgrade(control));
    let Some(runtime) = control.upgrade().map(|control| control.runtime.clone()) else {
        return;
    };
    runtime.spawn(async move {
        loop {
            let _ = tokio::time::timeout(LOOK_AGAIN, look.notified()).await;
            let Some(control) = control.upgrade() else {
                return;
            };
            if control.account_id().is_empty() {
                continue;
            }
            if let Err(why) = go_through(&control).await {
                tracing::debug!(%why, "what others did in shared chats has to wait");
            }
        }
    });
}

async fn go_through(control: &Arc<RemoteControl>) -> Result<(), String> {
    let account = control.account_id();
    let (chats, left) = {
        let db = control.build.open(TABLES)?;
        db.execute(
            "DELETE FROM build_shared_actions WHERE told = 1 AND at < ?1 AND state != 'taken'",
            params![now() - KEEP_ACTIONS_SECS],
        )
        .map_err(|error| error.to_string())?;
        let mut read = db
            .prepare("SELECT conversation, left_machine FROM build_shared WHERE account = ?1")
            .map_err(|error| error.to_string())?;
        let rows = read
            .query_map(params![account], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
            })
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(|error| error.to_string())?;
        let (left, chats): (Vec<_>, Vec<_>) = rows.into_iter().partition(|(_, left)| *left);
        (chats, left)
    };
    for (conversation, _) in left {
        let path = format!("/me/build-chats/{}/machine", encoded(&conversation));
        match control
            .realtime
            .put(&path, json!({ "in_machine": false }))
            .await
        {
            Ok(_) => save(control, &conversation, "", &[])?,
            Err(error) if error.status() == Some(404) => save(control, &conversation, "", &[])?,
            Err(error) => return Err(error.to_string()),
        }
    }
    tell_outcomes(control).await?;
    if chats.is_empty() {
        return Ok(());
    }
    let waiting = control
        .realtime
        .get("/me/build-chat-actions")
        .await
        .map_err(|error| error.to_string())?;
    for action in waiting["actions"].as_array().into_iter().flatten() {
        carry_out(control, action).await?;
    }
    tell_outcomes(control).await?;
    for (conversation, _) in chats {
        tell_live(control, &conversation).await?;
    }
    Ok(())
}

/// Tells the server what came of the actions it doesn't know about yet.
async fn tell_outcomes(control: &Arc<RemoteControl>) -> Result<(), String> {
    let untold = {
        let db = control.build.open(TABLES)?;
        let mut read = db
            .prepare(
                "SELECT conversation, id, state, reason, turn_id FROM build_shared_actions
                 WHERE account = ?1 AND told = 0 ORDER BY at LIMIT 200",
            )
            .map_err(|error| error.to_string())?;
        let rows = read
            .query_map(params![control.account_id()], |row| {
                Ok([
                    row.get::<_, String>(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ])
            })
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(|error| error.to_string())?;
        rows
    };
    for [conversation, id, state, reason, turn] in untold {
        let path = format!(
            "/me/build-chats/{}/actions/{}/finish",
            encoded(&conversation),
            encoded(&id)
        );
        let told = control
            .realtime
            .call(
                &path,
                json!({ "state": state, "reason": reason, "turn_id": turn }),
            )
            .await;
        match told {
            Ok(_) => {}
            // The chat isn't shared any more, so nobody waits to hear it.
            Err(error) if matches!(error.status(), Some(400 | 403 | 404)) => {}
            Err(error) => return Err(error.to_string()),
        }
        let db = control.build.open(TABLES)?;
        db.execute(
            "UPDATE build_shared_actions SET told = 1 WHERE account = ?1 AND conversation = ?2 AND id = ?3 AND state = ?4",
            params![control.account_id(), conversation, id, state],
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

struct Action<'a> {
    conversation: &'a str,
    id: &'a str,
    user: &'a str,
    kind: &'a str,
    request: &'a str,
    body: &'a Value,
}

fn note(
    control: &RemoteControl,
    action: &Action<'_>,
    state: &str,
    reason: &str,
    turn: &str,
) -> Result<(), String> {
    let db = control.build.open(TABLES)?;
    db.execute(
        "UPDATE build_shared_actions SET state = ?4, reason = ?5, told = 0,
             turn_id = CASE WHEN ?6 = '' THEN turn_id ELSE ?6 END
         WHERE account = ?1 AND conversation = ?2 AND id = ?3",
        params![
            control.account_id(),
            action.conversation,
            action.id,
            state,
            reason,
            turn
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Checks one action again and does it. An action that was already seen is never done a second time.
async fn carry_out(control: &Arc<RemoteControl>, given: &Value) -> Result<(), String> {
    let field = |name: &str| given[name].as_str().unwrap_or_default();
    let action = Action {
        conversation: field("session_id"),
        id: field("id"),
        user: field("user_id"),
        kind: field("kind"),
        request: field("request_id"),
        body: &given["body"],
    };
    if action.conversation.is_empty() || action.id.is_empty() || action.user.is_empty() {
        return Ok(());
    }
    let person =
        match person_now(control, action.conversation, action.user, Level::Work, true).await {
            Ok(person) => Ok(person),
            Err(NotDone::Later(why)) => return Err(why),
            Err(NotDone::Refused(why)) => Err(why),
        };
    let family = own_family(action.conversation, WakeKind::SharedMessage, action.id);
    let new = {
        let db = control.build.open(TABLES)?;
        db.execute(
            "INSERT OR IGNORE INTO build_shared_actions (account, conversation, id, user_id, family, state, at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'taken', ?6)",
            params![control.account_id(), action.conversation, action.id, action.user, family, now()],
        )
        .map_err(|error| error.to_string())?
            == 1
    };
    if !new {
        // This program may have stopped before the message was in line. The same key is never put there twice.
        if let ("message", Ok(person)) = (action.kind, &person) {
            if let Err(NotDone::Later(why) | NotDone::Refused(why)) =
                act(control, &action, person).await
            {
                return Err(why);
            }
        }
        // The server didn't hear what came of it.
        let db = control.build.open(TABLES)?;
        db.execute(
            "UPDATE build_shared_actions SET told = 0 WHERE account = ?1 AND conversation = ?2 AND id = ?3",
            params![control.account_id(), action.conversation, action.id],
        )
        .map_err(|error| error.to_string())?;
        return Ok(());
    }
    let done = match person {
        Ok(person) => act(control, &action, &person).await,
        Err(why) => Err(refused(why)),
    };
    let (outcome, detail) = match &done {
        Ok(_) => ("allowed", String::new()),
        Err(NotDone::Later(why) | NotDone::Refused(why)) => ("refused", why.clone()),
    };
    control.record_audit(
        &format!("person:{}", action.user),
        &format!("shared_chat.{}", action.kind),
        action.conversation,
        outcome,
        &detail,
    );
    match done {
        // A message is over when its turn is.
        Ok(false) => note(control, &action, "taken", "", ""),
        Ok(true) => note(control, &action, "done", "", ""),
        // It may have happened in part, so it isn't tried again by itself.
        Err(NotDone::Later(why) | NotDone::Refused(why)) => {
            note(control, &action, "refused", &why, "")
        }
    }
}

fn from_them(person: &Person) -> WakeSources {
    WakeSources {
        taint_outside: true,
        outside: vec![format!("a message from {}", person.username)],
        ..WakeSources::default()
    }
}

/// Answers whether the action is over already.
async fn act(
    control: &Arc<RemoteControl>,
    action: &Action<'_>,
    person: &Person,
) -> Result<bool, NotDone> {
    let by = format!("person:{}", person.user_id);
    let open = || {
        control
            .engines
            .of_conversation(action.conversation)
            .into_iter()
            .find(|session| session.open_turn.is_some())
    };
    match action.kind {
        "message" | "steer" => {
            let said = action.body["text"].as_str().unwrap_or_default().trim();
            if said.is_empty() {
                return Err(refused("There was nothing in it."));
            }
            // Before the agent reads a word of it, so everything it does from here on is held to the stricter rules.
            let db = control.build.open(TABLES)?;
            db.execute(
                "UPDATE build_shared SET spoke = 1 WHERE account = ?1 AND conversation = ?2",
                params![control.account_id(), action.conversation],
            )
            .map_err(|error| error.to_string())?;
            drop(db);
            let facts = format!("{} wrote:\n{said}", person.username);
            if let (true, Some(session)) = (action.kind == "steer", open()) {
                for run in control.agent_runs.all() {
                    if run.session_id == action.conversation {
                        control
                            .mcp_server
                            .carry_sources(&run.mcp_token, &from_them(person));
                    }
                }
                let turn = session.open_turn.clone().unwrap_or_default();
                let input = crate::engine::adapter::TurnInput {
                    turn: crate::engine::TurnId::from(turn.as_str()),
                    text: format!("{}\n\n{facts}", WakeKind::SharedMessage.direction()),
                    attachments: Vec::new(),
                    sender: by,
                    intent: crate::engine::items::InputIntent::Steer,
                };
                let input = serde_json::to_string(&input).map_err(|error| error.to_string())?;
                control
                    .engines
                    .send(
                        &session.session,
                        turn,
                        &input,
                        action.id.to_owned(),
                        Vec::new(),
                    )
                    .map_err(|error| refused(error.to_string()))?
                    .await
                    .map_err(|error| refused(error.to_string()))?;
                return Ok(true);
            }
            control
                .give_turn(OwnTurn {
                    conversation: action.conversation.to_owned(),
                    kind: WakeKind::SharedMessage,
                    key: action.id.to_owned(),
                    facts,
                    sources: from_them(person),
                })
                .map_err(refused)?;
            Ok(false)
        }
        "stop" => {
            let session = open().ok_or_else(|| refused("The agent wasn't working any more."))?;
            control
                .engines
                .stop(&session.session, by, false)
                .map_err(|error| refused(error.to_string()))?
                .await
                .map_err(|error| refused(error.to_string()))?;
            Ok(true)
        }
        "unqueue" => {
            take_back(control, action)?;
            Ok(true)
        }
        "answer" => {
            let allows = match action.body["answer"]["decision"].as_str() {
                Some("allow") => true,
                Some("deny") => false,
                _ => return Err(refused("That isn't an answer Misty knows.")),
            };
            let question = {
                let mut questions = lock(&control.build.sharing.questions);
                match questions.get(action.request) {
                    Some(question) if question.conversation == action.conversation => {
                        questions.remove(action.request)
                    }
                    _ => None,
                }
            };
            let said = Said {
                allows,
                name: person.username.clone(),
            };
            // The agent stopped waiting, or someone else was first.
            question
                .and_then(|question| question.answer.send(said).ok())
                .ok_or_else(|| {
                    refused("Someone already answered this, or the agent stopped waiting.")
                })?;
            Ok(true)
        }
        _ => Err(refused("This version of Misty doesn't know that.")),
    }
}

/// A person takes back their own message that hasn't started yet.
fn take_back(control: &Arc<RemoteControl>, action: &Action<'_>) -> Result<(), NotDone> {
    let meant = action.body["action_id"].as_str().unwrap_or_default();
    let db = control.build.open(TABLES)?;
    let family: Option<String> = db
        .query_row(
            "SELECT family FROM build_shared_actions WHERE account = ?1 AND conversation = ?2 AND id = ?3
                 AND user_id = ?4 AND state = 'taken'",
            params![control.account_id(), action.conversation, meant, action.user],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let family = family.ok_or_else(|| refused("That message isn't waiting any more."))?;
    if control
        .agent_runs
        .all()
        .iter()
        .any(|run| run.own_family == family)
    {
        return Err(refused(
            "The agent already works on it. You can stop it instead.",
        ));
    }
    control.wakes.stop_family(&family, "taken_back")?;
    note(
        control,
        &Action {
            id: meant,
            ..*action
        },
        "refused",
        "Taken back.",
        "",
    )?;
    Ok(())
}

/// Says what the others see besides the turns: the commands that wait for a yes, and the previews.
async fn tell_live(control: &Arc<RemoteControl>, conversation: &str) -> Result<(), String> {
    if !control.build.machines.has(conversation) {
        return Ok(());
    }
    let mut questions: Vec<(i64, Value)> = lock(&control.build.sharing.questions)
        .iter()
        .filter(|(_, question)| question.conversation == conversation)
        .map(|(id, question)| {
            let shown = json!({
                "id": id, "summary": question.summary, "details": question.details, "asked_at": question.asked_at,
            });
            (question.asked_at, shown)
        })
        .collect();
    questions.sort_by_key(|(at, _)| *at);
    let live = json!({
        "questions": questions.into_iter().map(|(_, shown)| shown).collect::<Vec<_>>(),
        "previews": machines::shared_previews(control, conversation),
    });
    let text = live.to_string();
    if lock(&control.build.sharing.live).get(conversation) == Some(&text) {
        return Ok(());
    }
    let path = format!("/me/build-chats/{}/live", encoded(conversation));
    match control.realtime.put(&path, json!({ "live": live })).await {
        Ok(_) => {}
        Err(error) if matches!(error.status(), Some(400 | 403 | 404)) => {}
        Err(error) => return Err(error.to_string()),
    }
    lock(&control.build.sharing.live).insert(conversation.to_owned(), text);
    Ok(())
}

pub(super) fn turn_ended(control: &Arc<RemoteControl>, ended: &TurnEnd<'_>) {
    if !ended.family.starts_with(super::OWN_FAMILY) {
        return;
    }
    let state = if ended.state == "done" {
        "done"
    } else {
        "refused"
    };
    let reason = match ended.state {
        "done" => "",
        "stopped" => "It was stopped.",
        _ => "The agent couldn't finish it.",
    };
    let changed = control.build.open(TABLES).and_then(|db| {
        db.execute(
            "UPDATE build_shared_actions SET state = ?4, reason = ?5, turn_id = ?6, told = 0
             WHERE account = ?1 AND conversation = ?2 AND family = ?3 AND state = 'taken'",
            params![
                control.account_id(),
                ended.conversation,
                ended.family,
                state,
                reason,
                ended.run_id
            ],
        )
        .map_err(|error| error.to_string())
    });
    match changed {
        Ok(0) => {}
        Ok(_) => control.build.sharing.look_again(),
        Err(why) => tracing::warn!(%why, "the end of someone's message couldn't be kept"),
    }
}

/// The chat stopped working on its own computer, so nobody else can work in it any more.
pub(super) fn machine_left(control: &Arc<RemoteControl>, conversation: &str) {
    let marked = control.build.open(TABLES).and_then(|db| {
        db.execute(
            "UPDATE build_shared SET left_machine = 1 WHERE account = ?1 AND conversation = ?2",
            params![control.account_id(), conversation],
        )
        .map_err(|error| error.to_string())
    });
    if let Err(why) = marked {
        tracing::warn!(%why, "the end of working together couldn't be kept");
    }
    close_questions(control, conversation);
    control.build.sharing.look_again();
}

impl RemoteControl {
    /// A turn Misty started runs now. When it is for someone's message, everyone sees which turn that is.
    pub(crate) fn own_turn_began(&self, conversation: &str, run_id: &str, family: &str) {
        let changed = self.build.open(TABLES).and_then(|db| {
            db.execute(
                "UPDATE build_shared_actions SET turn_id = ?4, told = 0
                 WHERE account = ?1 AND conversation = ?2 AND family = ?3 AND state = 'taken'",
                params![self.account_id(), conversation, family, run_id],
            )
            .map_err(|error| error.to_string())
        });
        match changed {
            Ok(0) => {}
            Ok(_) => self.build.sharing.look_again(),
            Err(why) => tracing::warn!(%why, "the turn of someone's message couldn't be kept"),
        }
    }

    /// Whether someone other than the owner has written in this chat and can still see what comes of it. What the agent
    /// does outside the chat's own computer then always asks the owner. When it can't be told, it counts as yes.
    pub(crate) fn others_wrote_in(&self, conversation: &str) -> bool {
        match shared(self, conversation) {
            Ok(shared) => shared.is_some_and(|shared| shared.spoke),
            Err(why) => {
                tracing::warn!(%why, "it couldn't be read who works in a chat");
                true
            }
        }
    }

    /// Lets the people who work in the chat answer a question about a command inside its own computer too.
    pub(crate) fn offer_to_others(
        self: &Arc<Self>,
        conversation: &str,
        id: &str,
        summary: &str,
        details: &str,
    ) -> Option<Offered> {
        let anyone = shared(self, conversation)
            .ok()
            .flatten()
            .is_some_and(|shared| {
                shared
                    .people
                    .iter()
                    .any(|person| person.level == Level::Work)
            });
        if !anyone || !self.build.machines.has(conversation) {
            return None;
        }
        let (answer, answered) = oneshot::channel();
        let clip = |text: &str, most: usize| text.chars().take(most).collect::<String>();
        lock(&self.build.sharing.questions).insert(
            id.to_owned(),
            Question {
                conversation: conversation.to_owned(),
                summary: clip(summary, 500),
                details: clip(details, 4000),
                asked_at: now(),
                answer,
            },
        );
        self.build.sharing.look_again();
        Some(Offered {
            control: self.clone(),
            id: id.to_owned(),
            answer: answered,
        })
    }

    /// The server's news about a shared chat.
    pub(crate) fn heard_shared_chat(&self, conversation: &str) {
        lock(&self.build.sharing.readers).remove(conversation);
        self.build.sharing.look_again();
    }

    /// Someone the chat is shared with looks at an app that runs in the chat's own computer. The port is looked up from
    /// the preview, so no other app on this computer can be asked for.
    pub(crate) async fn shared_preview(
        self: &Arc<Self>,
        args: &Value,
    ) -> Result<Value, (&'static str, String)> {
        let field = |name: &str| args[name].as_str().unwrap_or_default();
        let conversation = field("conversation");
        person_now(self, conversation, field("user_id"), Level::Read, false)
            .await
            .map_err(|why| match why {
                NotDone::Later(why) => ("unavailable", why),
                NotDone::Refused(why) => ("denied", why),
            })?;
        let port = machines::preview_port(self, conversation, field("preview_id"))
            .await
            .ok_or(("not_found", "That preview isn't running.".to_owned()))?;
        let bad = |why: &str| ("invalid", why.to_owned());
        let path = field("path");
        if !path.starts_with('/') || path.starts_with("//") {
            return Err(bad("That isn't a page of the preview."));
        }
        let url = reqwest::Url::parse(&format!("http://127.0.0.1:{port}{path}"))
            .ok()
            .filter(|url| {
                url.host_str() == Some("127.0.0.1") && url.port_or_known_default() == Some(port)
            })
            .ok_or_else(|| bad("That isn't a page of the preview."))?;
        let method = reqwest::Method::from_bytes(field("method").as_bytes())
            .map_err(|_| bad("Unknown method."))?;
        let body = base64::engine::general_purpose::STANDARD
            .decode(field("body"))
            .map_err(|_| bad("The request couldn't be read."))?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(PREVIEW_WAIT)
            .build()
            .map_err(|error| ("failed", error.to_string()))?;
        let mut request = client.request(method, url).body(body);
        for (name, value) in args["headers"].as_object().into_iter().flatten() {
            if let Some(value) = value.as_str() {
                request = request.header(name.as_str(), value);
            }
        }
        // The app sees the address it has here. Its reader's own address says nothing to it.
        request = request.header("host", format!("localhost:{port}"));
        let mut answer = request
            .send()
            .await
            .map_err(|_| ("unavailable", "The app didn't answer.".to_owned()))?;
        let headers: Vec<[String; 2]> = answer
            .headers()
            .iter()
            .filter(|(name, _)| PREVIEW_ANSWER_HEADERS.contains(&name.as_str()))
            .filter_map(|(name, value)| Some([name.to_string(), value.to_str().ok()?.to_owned()]))
            .collect();
        let status = answer.status().as_u16();
        let mut bytes = Vec::new();
        while let Some(more) = answer.chunk().await.map_err(|_| {
            (
                "unavailable",
                "The app stopped in the middle of its answer.".to_owned(),
            )
        })? {
            if bytes.len() + more.len() > MOST_PREVIEW_BYTES {
                return Err((
                    "too_large",
                    "That file is too large to open in a shared preview.".into(),
                ));
            }
            bytes.extend_from_slice(&more);
        }
        Ok(json!({
            "status": status,
            "headers": headers,
            "body": base64::engine::general_purpose::STANDARD.encode(bytes),
        }))
    }
}

/// What a person sees when their request for a page couldn't be answered.
pub(super) fn plain(error: &Failure) -> &'static str {
    match error.status() {
        Some(403 | 404) => "This chat isn't shared with you any more.",
        Some(409) => "The chat no longer has a computer of its own.",
        Some(413) => "That is too much to send to a shared preview.",
        Some(429) => "Too many requests at once. Try again in a moment.",
        _ => "The preview can't be reached right now. The owner's computer may be asleep.",
    }
}

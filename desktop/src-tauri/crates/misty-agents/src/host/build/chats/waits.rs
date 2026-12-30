//! What a chat waits for: a time, a command it left running, or another chat. Each gives the chat one turn, also after
//! this program or the computer was started again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use tokio::io::AsyncReadExt as _;
use tokio::sync::watch;

use super::{now, RemoteControl, TABLES};
use crate::host::build::tools::ToolCall;
use crate::host::build::{machines, OwnTurn};
use crate::host::runs::wakes::{clip_text, WakeKind, WakeSources, WakeState};

/// How many things one chat may wait for at once.
const MOST_OPEN: usize = 20;
/// How often a chat may go on by itself this way before its owner has to write again.
const MOST_IN_A_ROW: i64 = 100;
const LONGEST_WAIT: i64 = 30 * 24 * 60 * 60;
const USUAL_COMMAND: u64 = 60 * 60;
const LONGEST_COMMAND: u64 = 24 * 60 * 60;
/// The end of a command's output is what matters, so only that is kept.
const KEPT_OUTPUT: usize = 48 * 1024;
const TOLD_OUTPUT: usize = 1_100;
const LISTED_OUTPUT: usize = 12_000;
const MOST_NOTE: usize = 500;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The commands that run now, by the id of what waits for them. Sending `true` stops one.
#[derive(Default)]
pub(super) struct Running(Mutex<HashMap<String, watch::Sender<bool>>>);

impl Running {
    fn has(&self, id: &str) -> bool {
        lock(&self.0).contains_key(id)
    }

    fn stop(&self, id: &str) {
        if let Some(stop) = lock(&self.0).get(id) {
            let _ = stop.send(true);
        }
    }
}

#[derive(Clone)]
struct Wait {
    id: String,
    conversation: String,
    kind: String,
    note: String,
    due_at: Option<i64>,
    argv: Vec<String>,
    other: String,
    sources: WakeSources,
    state: String,
    result: String,
    output: String,
    created_at: i64,
    ended_at: Option<i64>,
}

const COLUMNS: &str = "id, conversation, kind, note, due_at, argv, other, sources, state, result, output, created_at, \
                       ended_at";

fn read_row(row: &Row<'_>) -> rusqlite::Result<Wait> {
    Ok(Wait {
        id: row.get(0)?,
        conversation: row.get(1)?,
        kind: row.get(2)?,
        note: row.get(3)?,
        due_at: row.get(4)?,
        argv: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_default(),
        other: row.get(6)?,
        // Sources that can't be read count as the least trusted ones.
        sources: serde_json::from_str(&row.get::<_, String>(7)?).unwrap_or(WakeSources {
            taint_private: true,
            taint_outside: true,
            ..WakeSources::default()
        }),
        state: row.get(8)?,
        result: row.get(9)?,
        output: row.get(10)?,
        created_at: row.get(11)?,
        ended_at: row.get(12)?,
    })
}

fn select(db: &Connection, rest: &str, with: &[&dyn rusqlite::ToSql]) -> Result<Vec<Wait>, String> {
    let mut read = db
        .prepare(&format!(
            "SELECT {COLUMNS} FROM build_chat_waits WHERE {rest}"
        ))
        .map_err(|error| error.to_string())?;
    let rows = read
        .query_map(with, read_row)
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<_, _>>()
        .map_err(|error| error.to_string())
}

fn open_waits(db: &Connection, account: &str, conversation: &str) -> Result<Vec<Wait>, String> {
    select(
        db,
        "account = ?1 AND conversation = ?2 AND state = 'open' ORDER BY created_at, id",
        &[&account, &conversation],
    )
}

impl Wait {
    fn command(&self) -> String {
        self.argv.join(" ")
    }

    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "note": self.note,
            "created_at": self.created_at,
            "due_at": self.due_at.filter(|_| self.kind == "time"),
            "command": self.command(),
            "ends_by": self.due_at.filter(|_| self.kind == "command"),
            "chat": self.other,
        })
    }
}

pub(super) fn list(
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<Vec<Value>, String> {
    Ok(open_waits(db, account, conversation)?
        .iter()
        .map(Wait::json)
        .collect())
}

/// What an open wait is for, in words that follow "Waits for".
pub(super) fn what_for(
    db: &Connection,
    account: &str,
    conversation: &str,
) -> Result<Option<&'static str>, String> {
    Ok(open_waits(db, account, conversation)?
        .first()
        .map(|wait| match wait.kind.as_str() {
            "time" => "a timer",
            "command" => "a command",
            _ => "another chat",
        }))
}

pub(super) fn counts(db: &Connection, account: &str) -> Result<HashMap<String, usize>, String> {
    let mut read = db
        .prepare(
            "SELECT conversation, COUNT(*) FROM build_chat_waits WHERE account = ?1 AND state = 'open'
             GROUP BY conversation",
        )
        .map_err(|error| error.to_string())?;
    let rows = read
        .query_map(params![account], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|error| error.to_string())?;
    rows.map(|row| row.map(|(id, count)| (id, usize::try_from(count).unwrap_or(0))))
        .collect::<Result<_, _>>()
        .map_err(|error| error.to_string())
}

struct NewWait<'a> {
    kind: &'a str,
    note: String,
    due_at: Option<i64>,
    argv: Vec<String>,
    cwd: String,
    other: String,
}

fn note(call: &ToolCall<'_>) -> Result<String, String> {
    let note = call.args["note"].as_str().unwrap_or_default().trim();
    if note.is_empty() {
        return Err("Say in `note` what to do then.".into());
    }
    Ok(clip_text(note, MOST_NOTE))
}

/// The wait an earlier call with the same request made.
fn made_before(
    db: &Connection,
    account: &str,
    call: &ToolCall<'_>,
) -> Result<Option<Wait>, String> {
    let request = call.args["requestId"].as_str().unwrap_or_default().trim();
    if request.is_empty() {
        return Ok(None);
    }
    Ok(select(
        db,
        "account = ?1 AND conversation = ?2 AND request_id = ?3",
        &[&account, &call.conversation, &request],
    )?
    .pop())
}

fn room_for_one(db: &Connection, account: &str, conversation: &str) -> Result<(), String> {
    if open_waits(db, account, conversation)?.len() >= MOST_OPEN {
        return Err(format!(
            "This chat already waits for {MOST_OPEN} things. Stop waiting for one of them first."
        ));
    }
    if in_a_row(db, account, conversation)? >= MOST_IN_A_ROW {
        return Err(format!(
            "This chat went on by itself {MOST_IN_A_ROW} times since its owner last wrote. Tell them where things \
             stand and end your answer."
        ));
    }
    Ok(())
}

fn insert(
    db: &Connection,
    account: &str,
    id: &str,
    call: &ToolCall<'_>,
    wait: &NewWait<'_>,
) -> Result<(), String> {
    let request = call.args["requestId"].as_str().unwrap_or_default().trim();
    db.execute(
        "INSERT INTO build_chat_waits (account, id, conversation, run_id, request_id, kind, note, due_at, argv, cwd,
                                       other, sources, state, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'open', ?13)",
        params![
            account,
            id,
            call.conversation,
            call.run.job_id,
            if request.is_empty() { id } else { request },
            wait.kind,
            wait.note,
            wait.due_at,
            serde_json::to_string(&wait.argv).map_err(|error| error.to_string())?,
            wait.cwd,
            wait.other,
            serde_json::to_string(&call.sources).map_err(|error| error.to_string())?,
            now()
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn new_id() -> String {
    crate::host::remote::remote_control::random_id("wait_")
}

const FINISH: &str =
    "Finish your answer now. This chat gets a new turn when it happens, so don't check again and \
                      again.";

pub(super) fn wake_at(control: &Arc<RemoteControl>, call: &ToolCall<'_>) -> Result<Value, String> {
    let account = control.account_id();
    let note = note(call)?;
    let start = now();
    let due = match (
        call.args["at"]
            .as_str()
            .map(str::trim)
            .filter(|at| !at.is_empty()),
        call.args["inMinutes"].as_i64(),
    ) {
        (Some(_), Some(_)) => return Err("Give either `at` or `inMinutes`, not both.".into()),
        (Some(at), None) => at
            .parse::<jiff::Timestamp>()
            .map_err(|_| "Give the time like 2026-03-09T14:00:00Z.")?
            .as_second(),
        (None, Some(minutes)) if minutes > 0 => start.saturating_add(minutes.saturating_mul(60)),
        _ => return Err("Say when, with `at` or `inMinutes`.".into()),
    };
    if due <= start {
        return Err("That time has already passed.".into());
    }
    if due - start > LONGEST_WAIT {
        return Err("A chat can wait for 30 days at most.".into());
    }
    let db = control.build.open(TABLES)?;
    let id = if let Some(before) = made_before(&db, &account, call)? {
        before.id
    } else {
        room_for_one(&db, &account, call.conversation)?;
        let id = new_id();
        insert(
            &db,
            &account,
            &id,
            call,
            &NewWait {
                kind: "time",
                note,
                due_at: Some(due),
                argv: Vec::new(),
                cwd: String::new(),
                other: String::new(),
            },
        )?;
        id
    };
    super::changed(control, call.conversation);
    Ok(json!({ "wakeId": id, "at": due, "next": FINISH }))
}

fn busy(control: &RemoteControl, conversation: &str) -> bool {
    control.is_target_busy(conversation)
        || control
            .wakes
            .events_for_target(conversation, Some(WakeState::Waiting))
            .is_ok_and(|events| !events.is_empty())
}

pub(super) fn wake_chat(
    control: &Arc<RemoteControl>,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    let account = control.account_id();
    let note = note(call)?;
    let other = crate::host::build::text(call.args, "sessionId")?;
    if other == call.conversation {
        return Err("A chat can't wait for itself.".into());
    }
    if control.wakes.load_chat_wake_context(other)?.is_none() {
        return Err("This computer has no such chat that already took a turn.".into());
    }
    if !busy(control, other) {
        return Ok(json!({
            "finished": true,
            "next": "That chat isn't working on anything now, so there is nothing to wait for."
        }));
    }
    let db = control.build.open(TABLES)?;
    let id = if let Some(before) = made_before(&db, &account, call)? {
        before.id
    } else {
        room_for_one(&db, &account, call.conversation)?;
        let id = new_id();
        insert(
            &db,
            &account,
            &id,
            call,
            &NewWait {
                kind: "chat",
                note,
                due_at: None,
                argv: Vec::new(),
                cwd: String::new(),
                other: other.to_owned(),
            },
        )?;
        id
    };
    super::changed(control, call.conversation);
    Ok(json!({ "wakeId": id, "next": FINISH }))
}

/// The folder a command runs in: the chat's own, or one inside it once every link is followed.
fn folder_of(call: &ToolCall<'_>) -> Result<PathBuf, String> {
    let root = call
        .folder
        .as_ref()
        .ok_or("This chat has no folder to run a command in.")?;
    let root =
        std::fs::canonicalize(root).map_err(|_| "This chat's folder isn't there any more.")?;
    let asked = call.args["cwd"].as_str().unwrap_or_default().trim();
    if asked.is_empty() {
        return Ok(root);
    }
    let folder = std::fs::canonicalize(root.join(asked))
        .map_err(|_| format!("{asked} isn't a folder of this chat."))?;
    if !folder.starts_with(&root) || !folder.is_dir() {
        return Err(format!("{asked} isn't a folder of this chat."));
    }
    Ok(folder)
}

/// Inside a chat's own computer the folder is checked there. Here only a way out of the chat's folder is refused.
fn folder_there(call: &ToolCall<'_>) -> Result<PathBuf, String> {
    let root = call
        .folder
        .clone()
        .ok_or("This chat has no folder to run a command in.")?;
    let asked = Path::new(call.args["cwd"].as_str().unwrap_or_default().trim());
    let out = |part: std::path::Component<'_>| matches!(part, std::path::Component::ParentDir);
    if asked.components().any(out) || (asked.is_absolute() && !asked.starts_with(&root)) {
        return Err(format!("{} isn't a folder of this chat.", asked.display()));
    }
    Ok(root.join(asked))
}

pub(super) fn wake_command(
    control: &Arc<RemoteControl>,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    let account = control.account_id();
    let note = note(call)?;
    let argv: Vec<String> = call.args["argv"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|part| part.as_str().map(str::to_owned))
        .collect::<Option<_>>()
        .ok_or("Give the command as a list of words.")?;
    if argv.first().is_none_or(|program| program.trim().is_empty())
        || argv.iter().any(|part| part.contains('\0'))
    {
        return Err("Give the command as a list of words, the program first.".into());
    }
    let there = control.build.machines.has(call.conversation);
    let folder = if there {
        folder_there(call)?
    } else {
        folder_of(call)?
    };
    let seconds = call.args["timeoutSecs"]
        .as_u64()
        .unwrap_or(USUAL_COMMAND)
        .clamp(1, LONGEST_COMMAND);
    let db = control.build.open(TABLES)?;
    if let Some(before) = made_before(&db, &account, call)? {
        return Ok(json!({ "wakeId": before.id, "next": FINISH }));
    }
    room_for_one(&db, &account, call.conversation)?;
    let id = new_id();
    let (stop, stopped) = watch::channel(false);
    // It counts as running before it is written down, so nothing takes it for one that was cut off.
    lock(&control.build.chats.running.0).insert(id.clone(), stop);
    let ends_by = now().saturating_add(i64::try_from(seconds).unwrap_or(i64::MAX));
    let kept = insert(
        &db,
        &account,
        &id,
        call,
        &NewWait {
            kind: "command",
            note,
            due_at: Some(ends_by),
            argv: argv.clone(),
            cwd: folder.to_string_lossy().into_owned(),
            other: String::new(),
        },
    );
    if let Err(why) = kept {
        lock(&control.build.chats.running.0).remove(&id);
        return Err(why);
    }
    let (this, conversation, wait) = (control.clone(), call.conversation.to_owned(), id.clone());
    control.runtime.spawn(async move {
        let ended = if there {
            run_there(&this, &conversation, &argv, &folder, seconds, stopped).await
        } else {
            run_here(&argv, &folder, seconds, stopped).await
        };
        command_ended(&this, &account, &wait, &ended);
        lock(&this.build.chats.running.0).remove(&wait);
    });
    super::changed(control, call.conversation);
    Ok(json!({ "wakeId": id, "next": FINISH }))
}

struct Ended {
    /// What happened, in words that follow the command.
    how: String,
    output: String,
    stopped: bool,
}

impl Ended {
    fn failed(how: String) -> Self {
        Self {
            how,
            output: String::new(),
            stopped: false,
        }
    }

    fn with(exit: Option<i32>, timed_out: bool, seconds: u64, output: String) -> Self {
        let how = if timed_out {
            format!(
                "was stopped because it took longer than {}",
                spoken(seconds)
            )
        } else {
            match exit {
                Some(0) => "ended well (exit code 0)".to_owned(),
                Some(code) => format!("failed (exit code {code})"),
                None => "was ended from outside".to_owned(),
            }
        };
        Self {
            how,
            output,
            stopped: false,
        }
    }
}

fn spoken(seconds: u64) -> String {
    match seconds {
        0..=119 => format!("{seconds} seconds"),
        120..=7199 => format!("{} minutes", seconds / 60),
        _ => format!("{} hours", seconds / 3600),
    }
}

fn cleaned(output: &[u8]) -> String {
    let text = String::from_utf8_lossy(output);
    crate::engine::redact::redact_secrets(text.trim())
}

async fn asked_to_stop(stopped: &mut watch::Receiver<bool>) {
    let _ = stopped.wait_for(|stop| *stop).await;
}

async fn run_there(
    control: &Arc<RemoteControl>,
    conversation: &str,
    argv: &[String],
    folder: &Path,
    seconds: u64,
    mut stopped: watch::Receiver<bool>,
) -> Ended {
    let folder = folder.to_string_lossy();
    // Letting go of it stops the command there.
    tokio::select! {
        ran = machines::run_in(control, conversation, argv, Some(folder.as_ref()), seconds) => match ran {
            Ok(ran) => {
                let output = cleaned(ran.output.as_bytes());
                Ended::with(ran.exit_code, ran.timed_out, seconds, output)
            }
            Err(why) => Ended::failed(format!("couldn't run: {why}")),
        },
        () = asked_to_stop(&mut stopped) => Ended {
            how: "was stopped".into(),
            output: String::new(),
            stopped: true,
        },
    }
}

/// Reads both ends of a command together, so its errors stand where they happened.
async fn keep_output(from: impl tokio::io::AsyncRead + Unpin, kept: Arc<Mutex<Vec<u8>>>) {
    let mut from = from;
    let mut chunk = vec![0_u8; 8192];
    while let Ok(read) = from.read(&mut chunk).await {
        if read == 0 {
            break;
        }
        let mut kept = lock(&kept);
        kept.extend_from_slice(&chunk[..read]);
        if kept.len() > KEPT_OUTPUT * 2 {
            let cut = kept.len() - KEPT_OUTPUT;
            kept.drain(..cut);
        }
    }
}

async fn run_here(
    argv: &[String],
    folder: &Path,
    seconds: u64,
    mut stopped: watch::Receiver<bool>,
) -> Ended {
    let mut command = tokio::process::Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .current_dir(folder)
        .env_clear()
        .envs(misty_core::run_env::run_env(
            &[],
            misty_core::project::search_path::search_path(),
        ))
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ended::failed(format!("couldn't start: {} isn't installed here", argv[0]))
        }
        Err(error) => return Ended::failed(format!("couldn't start: {error}")),
    };
    let kept: Arc<Mutex<Vec<u8>>> = Arc::default();
    let mut readers = tokio::task::JoinSet::new();
    if let Some(out) = child.stdout.take() {
        readers.spawn(keep_output(out, kept.clone()));
    }
    if let Some(errors) = child.stderr.take() {
        readers.spawn(keep_output(errors, kept.clone()));
    }
    let (status, timed_out, stop) = tokio::select! {
        status = child.wait() => (status.ok(), false, false),
        () = tokio::time::sleep(Duration::from_secs(seconds)) => {
            end(&mut child).await;
            (None, true, false)
        }
        () = asked_to_stop(&mut stopped) => {
            end(&mut child).await;
            (None, false, true)
        }
    };
    // Something it left running may hold its output open, so this doesn't wait long.
    let _ = tokio::time::timeout(Duration::from_millis(500), async {
        while readers.join_next().await.is_some() {}
    })
    .await;
    let output = {
        let kept = lock(&kept);
        cleaned(&kept[kept.len().saturating_sub(KEPT_OUTPUT)..])
    };
    if stop {
        return Ended {
            how: "was stopped".into(),
            output,
            stopped: true,
        };
    }
    Ended::with(
        status.and_then(|status| status.code()),
        timed_out,
        seconds,
        output,
    )
}

async fn end(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(group) = child.id().and_then(|id| i32::try_from(id).ok()) {
        // SAFETY: the command was started as the leader of a group of its own, and it hasn't been waited for yet.
        unsafe {
            libc::killpg(group, libc::SIGTERM);
        }
        let ended = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
        // What it started may still run after it.
        unsafe {
            libc::killpg(group, libc::SIGKILL);
        }
        if ended.is_ok() {
            return;
        }
    }
    let _ = child.kill().await;
}

fn tail(text: &str, most: usize) -> String {
    let count = text.chars().count();
    if count <= most {
        return text.to_owned();
    }
    let kept: String = text.chars().skip(count - most).collect();
    format!("…{kept}")
}

fn command_ended(control: &Arc<RemoteControl>, account: &str, id: &str, ended: &Ended) {
    let told = (|| -> Result<(), String> {
        let db = control.build.open(TABLES)?;
        let kept = tail(&ended.output, LISTED_OUTPUT);
        db.execute(
            "UPDATE build_chat_waits SET result = ?3, output = ?4 WHERE account = ?1 AND id = ?2",
            params![account, id, ended.how, kept],
        )
        .map_err(|error| error.to_string())?;
        // The one who stopped it knows already.
        if ended.stopped {
            return Ok(());
        }
        let Some(wait) = select(
            &db,
            "account = ?1 AND id = ?2 AND state = 'open'",
            &[&account, &id],
        )?
        .pop() else {
            return Ok(());
        };
        tell_command(control, &db, account, &wait)
    })();
    if let Err(why) = told {
        tracing::warn!(%why, "a chat couldn't be told that its command ended; it is tried again");
    }
}

fn tell_command(
    control: &Arc<RemoteControl>,
    db: &Connection,
    account: &str,
    wait: &Wait,
) -> Result<(), String> {
    let mut facts = format!(
        "The command `{}` {}.\nWhat this chat wanted it for: {}",
        clip_text(&wait.command(), 200),
        wait.result,
        wait.note
    );
    if !wait.output.is_empty() {
        facts.push_str(&format!(
            "\nThe end of its output (wake.list has more of it):\n{}",
            tail(&wait.output, TOLD_OUTPUT)
        ));
    }
    fire(
        control,
        db,
        account,
        wait,
        WakeKind::CommandEnded,
        facts,
        wait.sources.clone(),
    )
}

fn fire(
    control: &Arc<RemoteControl>,
    db: &Connection,
    account: &str,
    wait: &Wait,
    kind: WakeKind,
    facts: String,
    sources: WakeSources,
) -> Result<(), String> {
    // The turn is saved first. When this stops in between, the same key gives no second turn.
    control.give_turn(OwnTurn {
        conversation: wait.conversation.clone(),
        kind,
        key: format!("wait:{}", wait.id),
        facts,
        sources,
    })?;
    db.execute(
        "UPDATE build_chat_waits SET state = 'ended', ended_at = ?3 WHERE account = ?1 AND id = ?2 AND state = 'open'",
        params![account, wait.id, now()],
    )
    .map_err(|error| error.to_string())?;
    super::changed(control, &wait.conversation);
    Ok(())
}

/// Gives the turns whose time has come. Answers when to look again.
pub(super) fn tick(
    control: &Arc<RemoteControl>,
    db: &Connection,
    account: &str,
) -> Result<Option<i64>, String> {
    let mut next = None;
    for wait in select(
        db,
        "account = ?1 AND state = 'open' ORDER BY created_at, id",
        &[&account],
    )? {
        let fired = match wait.kind.as_str() {
            "time" => {
                let due = wait.due_at.unwrap_or(0);
                if due > now() {
                    next = Some(next.map_or(due, |at: i64| at.min(due)));
                    continue;
                }
                let facts = format!(
                    "This chat asked to be woken now.\nWhat it wanted to do then: {}",
                    wait.note
                );
                fire(
                    control,
                    db,
                    account,
                    &wait,
                    WakeKind::Timer,
                    facts,
                    wait.sources.clone(),
                )
            }
            "command" => {
                if control.build.chats.running.has(&wait.id) {
                    continue;
                }
                if wait.result.is_empty() {
                    let cut = Wait {
                        result: "was cut off, because Misty or this computer stopped while it ran. It didn't finish, \
                                 and nothing of it runs any more. Check what it already did before you run it again"
                            .into(),
                        ..wait.clone()
                    };
                    tell_command(control, db, account, &cut)
                } else {
                    tell_command(control, db, account, &wait)
                }
            }
            _ => {
                if busy(control, &wait.other) {
                    continue;
                }
                let mut sources = wait.sources.clone();
                if let Some(other) = control.wakes.load_chat_wake_context(&wait.other)? {
                    sources.merge(&other.sources());
                }
                let facts = format!(
                    "The chat {} finished what it was doing. Read it with the chat tools when you need what it \
                     says.\nWhat this chat waited for it for: {}",
                    wait.other, wait.note
                );
                fire(
                    control,
                    db,
                    account,
                    &wait,
                    WakeKind::ChatFinished,
                    facts,
                    sources,
                )
            }
        };
        if let Err(why) = fired {
            tracing::warn!(%why, "a waiting chat couldn't be woken; it is tried again");
        }
    }
    Ok(next)
}

pub(super) fn cancel(
    control: &Arc<RemoteControl>,
    db: &Connection,
    account: &str,
    conversation: &str,
    id: &str,
) -> Result<(), String> {
    let changed = db
        .execute(
            "UPDATE build_chat_waits SET state = 'cancelled', ended_at = ?4
             WHERE account = ?1 AND conversation = ?2 AND id = ?3 AND state = 'open'",
            params![account, conversation, id, now()],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("This chat doesn't wait for that any more.".into());
    }
    control.build.chats.running.stop(id);
    super::changed(control, conversation);
    Ok(())
}

/// Stop ends what the stopped answer had set up. What the chat waited for before that stays.
pub(super) fn cancel_of_run(
    control: &Arc<RemoteControl>,
    db: &Connection,
    account: &str,
    conversation: &str,
    run_id: &str,
) -> Result<(), String> {
    let ids: Vec<String> = {
        let mut read = db
            .prepare(
                "SELECT id FROM build_chat_waits
                 WHERE account = ?1 AND conversation = ?2 AND run_id = ?3 AND state = 'open'",
            )
            .map_err(|error| error.to_string())?;
        let rows = read
            .query_map(params![account, conversation, run_id], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<_, _>>()
            .map_err(|error| error.to_string())?
    };
    for id in ids {
        cancel(control, db, account, conversation, &id)?;
    }
    Ok(())
}

pub(super) fn wake_list(
    control: &Arc<RemoteControl>,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    let account = control.account_id();
    let db = control.build.open(TABLES)?;
    let ended: Vec<Value> = select(
        &db,
        "account = ?1 AND conversation = ?2 AND kind = 'command' AND state <> 'open'
         ORDER BY ended_at DESC LIMIT 5",
        &[&account, &call.conversation],
    )?
    .iter()
    .map(|wait| {
        json!({
            "wakeId": wait.id,
            "command": wait.command(),
            "state": wait.state,
            "result": wait.result,
            "output": wait.output,
            "endedAt": wait.ended_at,
        })
    })
    .collect();
    Ok(json!({
        "waiting": list(&db, &account, call.conversation)?,
        "endedCommands": ended,
    }))
}

pub(super) fn wake_cancel(
    control: &Arc<RemoteControl>,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    let id = crate::host::build::text(call.args, "wakeId")?;
    let db = control.build.open(TABLES)?;
    cancel(control, &db, &control.account_id(), call.conversation, id)?;
    Ok(json!({ "ok": true }))
}

fn in_a_row(db: &Connection, account: &str, conversation: &str) -> Result<i64, String> {
    db.query_row(
        "SELECT turns FROM build_chat_alone WHERE account = ?1 AND conversation = ?2",
        params![account, conversation],
        |row| row.get(0),
    )
    .optional()
    .map(Option::unwrap_or_default)
    .map_err(|error| error.to_string())
}

/// Counts the turns a chat took by itself since its owner last wrote.
pub(super) fn count_turn(
    db: &Connection,
    account: &str,
    conversation: &str,
    by_owner: bool,
) -> Result<(), String> {
    let turns = if by_owner {
        0
    } else {
        in_a_row(db, account, conversation)?.saturating_add(1)
    };
    db.execute(
        "INSERT INTO build_chat_alone (account, conversation, turns) VALUES (?1, ?2, ?3)
         ON CONFLICT (account, conversation) DO UPDATE SET turns = excluded.turns",
        params![account, conversation, turns],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

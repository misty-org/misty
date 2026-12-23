//! Messages the owner sent to this computer's agents from another device. The server keeps each one until this
//! computer takes it, so it can wait while the computer sleeps. Every message is signed by the device it came from
//! and checked here again, so the server can't make up or change one.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use engine::items::Attachment;
use protocol::{HostError, HostEvent, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use super::{
    computer_name, lock, now_secs, RemoteControl, RemoteTurnStartParams, RemoteTurnStartResult,
    REMOTE_ENGINE_CLIENT,
};
use crate::realtime::Failure;

pub(super) const CONVERSATION_MESSAGE: &str = "conversation.message";
pub(super) const BOT_MESSAGE: &str = "bot.message";
const PATH: &str = "/me/queued-messages";
const FINISHED_FILE: &str = "queued_messages.json";
const FILES_FOLDER: &str = "queued_files";
const QUEUED_TURN: &str = "queued_";
const SETTLED: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
/// A day longer than the server keeps a message, so one that was finished is never old enough to be forgotten first.
const MAX_AGE_SECS: u64 = 15 * 24 * 60 * 60;
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Clone, Deserialize)]
struct Queued {
    id: String,
    session_id: String,
    target_device_id: String,
    from_device_id: String,
    from_jkt: String,
    op: String,
    args: String,
    proof: String,
    state: String,
}

#[derive(Deserialize)]
struct SignedFile {
    id: String,
    name: String,
    mime: String,
    sha256: String,
}

#[derive(Deserialize)]
struct BotMessage {
    text: String,
    provider: String,
    model: Option<String>,
    effort: Option<String>,
    approval_policy: Option<String>,
    location: Option<String>,
    instructions: Option<String>,
    #[serde(default)]
    attachments: Vec<SignedFile>,
}

#[derive(Default, Serialize, Deserialize)]
struct Finished {
    messages: HashMap<String, FinishedMessage>,
}

#[derive(Serialize, Deserialize)]
struct FinishedMessage {
    at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refusal: Option<String>,
}

pub(super) struct Queue {
    finished_path: PathBuf,
    files: PathBuf,
    finished: Mutex<Finished>,
    /// One read at a time. A wake that comes during a read makes it read once more.
    reading: tokio::sync::Mutex<()>,
    wanted: AtomicBool,
    /// Bot conversations whose open turn is being waited for.
    waiting_for: Mutex<HashSet<String>>,
}

impl Queue {
    pub(super) fn new(dir: &Path) -> Self {
        let finished_path = dir.join(FINISHED_FILE);
        Self {
            finished: Mutex::new(
                crate::terminal::persist::io::load_json(&finished_path).unwrap_or_default(),
            ),
            finished_path,
            files: dir.join(FILES_FOLDER),
            reading: tokio::sync::Mutex::default(),
            wanted: AtomicBool::new(false),
            waiting_for: Mutex::default(),
        }
    }

    /// The folder that holds what was attached to a conversation's messages.
    pub(super) fn files_of(&self, session: &str) -> PathBuf {
        let name = format!("{:x}", Sha256::digest(session.as_bytes()));
        self.files.join(&name[..32])
    }

    /// Answers with the refusal a message was finished with, or `None` inside when it ran.
    fn finished(&self, id: &str) -> Option<Option<String>> {
        lock(&self.finished)
            .messages
            .get(id)
            .map(|message| message.refusal.clone())
    }

    /// Remembers that a message is over before the server hears it, so a lost answer never runs it again.
    fn finish(&self, id: &str, refusal: Option<&str>) -> std::io::Result<()> {
        let now = now_secs();
        let mut finished = lock(&self.finished);
        finished
            .messages
            .retain(|_, message| now.saturating_sub(message.at) <= MAX_AGE_SECS);
        finished
            .messages
            .entry(id.to_owned())
            .or_insert_with(|| FinishedMessage {
                at: now,
                refusal: refusal.map(str::to_owned),
            });
        crate::terminal::persist::io::save_json_to_path(&self.finished_path, &*finished)
    }

    /// Where a file that came with a message goes, whatever it was called.
    pub(super) fn place_of(
        &self,
        session: &str,
        turn: &str,
        index: usize,
        (name, mime): (&str, &str),
    ) -> PathBuf {
        let name = engine::attached_files::file_name(name, mime, index);
        self.files_of(session)
            .join(turn)
            .join(format!("{}-{name}", index + 1))
    }

    fn keep_file(
        &self,
        message: &Queued,
        index: usize,
        file: &SignedFile,
        bytes: &[u8],
    ) -> std::io::Result<PathBuf> {
        let named = (file.name.as_str(), file.mime.as_str());
        let path = self.place_of(&message.session_id, &turn_of(&message.id), index, named);
        write_file(&path, bytes)?;
        Ok(path)
    }

    /// Removes files that came with a run in a project once nothing is kept of that run.
    pub(super) fn sweep_run_files(&self, kept: impl Fn(&str) -> bool) {
        let folders = |of: &Path| std::fs::read_dir(of).into_iter().flatten().flatten();
        for run in folders(&self.files).flat_map(|session| folders(&session.path())) {
            let name = run.file_name();
            let Some(name) = name.to_str().filter(|name| !name.starts_with(QUEUED_TURN)) else {
                continue;
            };
            // A run that only just came may not be written down yet.
            let settled = run
                .metadata()
                .and_then(|about| about.modified())
                .is_ok_and(|at| at.elapsed().is_ok_and(|age| age >= SETTLED));
            if settled && !kept(name) {
                let _ = std::fs::remove_dir_all(run.path());
            }
        }
    }
}

/// Why a message can't run. A refusal is final and shown to the person who sent it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Problem {
    Refused(String),
    Later(String),
}

impl From<Failure> for Problem {
    fn from(failure: Failure) -> Self {
        Self::Later(match failure {
            Failure::SignedOut => "This computer is signed out.".to_owned(),
            Failure::Server(why) => why,
        })
    }
}

impl From<Problem> for HostError {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::Refused(why) => Self::Denied(why),
            Problem::Later(why) => Self::Failed(why),
        }
    }
}

fn refused(why: &str) -> Problem {
    Problem::Refused(why.to_owned())
}

pub(super) fn write_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, bytes)
}

/// The turn a message starts. It is made from the message, so the same message never starts a second one.
fn turn_of(message: &str) -> String {
    format!("{QUEUED_TURN}{message}")
}

fn message_path(id: &str, then: &str) -> String {
    format!("{PATH}/{id}/{then}")
}

impl RemoteControl {
    /// Looks for messages that can start now. Called when this computer connects, when the server says there is
    /// something new, and when a Bot that had messages waiting finishes a turn.
    pub(crate) fn read_queue(self: &Arc<Self>) {
        if self.queue.wanted.swap(true, Ordering::AcqRel) {
            return;
        }
        let this = self.clone();
        self.runtime.spawn(async move {
            let _one = this.queue.reading.lock().await;
            this.queue.wanted.store(false, Ordering::Release);
            match this.queued_messages().await {
                Ok(messages) => this.start_bot_messages(messages).await,
                Err(Problem::Later(why) | Problem::Refused(why)) => {
                    tracing::debug!(%why, "couldn't read the messages waiting for this computer");
                }
            }
        });
    }

    async fn queued_messages(&self) -> Result<Vec<Queued>, Problem> {
        #[derive(Deserialize)]
        struct Answer {
            messages: Vec<Queued>,
        }
        if !self.settings.kept().remote_control {
            return Err(Problem::Later(
                "Remote control is off on this computer.".into(),
            ));
        }
        let answer = self.realtime.get(PATH).await?;
        let answer: Answer = serde_json::from_value(answer)
            .map_err(|_| Problem::Later("The server's answer can't be read.".into()))?;
        let own = lock(&self.device_id).clone().unwrap_or_default();
        Ok(answer
            .messages
            .into_iter()
            .filter(|message| message.target_device_id == own && message.state != "refused")
            .collect())
    }

    /// Starts the first message of every Bot that isn't working. The rest wait for that turn to end.
    async fn start_bot_messages(self: &Arc<Self>, messages: Vec<Queued>) {
        let mut seen = HashSet::new();
        for message in messages.iter().filter(|message| message.op == BOT_MESSAGE) {
            if self.queue.finished(&message.id).is_some() {
                let _ = self.finish_queued(&message.id, None).await;
                continue;
            }
            if !seen.insert(message.session_id.as_str()) {
                self.read_queue_after_turn(&message.session_id);
                continue;
            }
            let busy = self
                .engines
                .session_info(&message.session_id)
                .is_some_and(|info| info.open_turn.is_some());
            if busy {
                self.read_queue_after_turn(&message.session_id);
                continue;
            }
            match self.start_bot_message(message).await {
                Ok(()) => {}
                Err(Problem::Refused(why)) => {
                    let _ = self.finish_queued(&message.id, Some(&why)).await;
                }
                Err(Problem::Later(why)) => {
                    tracing::warn!(%why, "a queued message has to wait");
                }
            }
        }
    }

    fn read_queue_after_turn(self: &Arc<Self>, session: &str) {
        if !lock(&self.queue.waiting_for).insert(session.to_owned()) {
            return;
        }
        let sink = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let (over, turn_over) = tokio::sync::oneshot::channel();
        let over = Mutex::new(Some(over));
        let watched = session.to_owned();
        self.clients.insert_broadcast_sink(
            sink,
            Arc::new(move |event| {
                let ended = match &event {
                    HostEvent::EngineClosed { session } => *session == watched,
                    HostEvent::EngineOutput {
                        session, output, ..
                    } => {
                        *session == watched
                            && matches!(
                                serde_json::from_str(output),
                                Ok(engine::EngineOutput::Terminal(_))
                            )
                    }
                    _ => false,
                };
                if ended {
                    if let Some(over) = lock(&over).take() {
                        let _ = over.send(());
                    }
                }
            }),
        );
        let this = Arc::downgrade(self);
        let clients = self.clients.clone();
        let session = session.to_owned();
        self.runtime.spawn(async move {
            // Looks again now and then, in case the turn ended just before the watch began.
            let _ = tokio::time::timeout(LOOK_AGAIN, turn_over).await;
            clients.remove_broadcast_sink(sink);
            if let Some(this) = this.upgrade() {
                lock(&this.queue.waiting_for).remove(&session);
                this.read_queue();
            }
        });
    }

    async fn start_bot_message(self: &Arc<Self>, message: &Queued) -> Result<(), Problem> {
        let args = self.take_queued(message).await?;
        let asked: BotMessage = serde_json::from_value(args)
            .map_err(|_| refused("This computer can't read that message."))?;
        let files = self.queued_files(message, &asked.attachments).await?;
        let (images, others): (Vec<_>, Vec<_>) = files
            .into_iter()
            .partition(|(attachment, _)| is_image(attachment));
        let others: Vec<PathBuf> = others.into_iter().map(|(_, path)| path).collect();
        let turn = turn_of(&message.id);
        let started = self
            .start_bot_turn(RemoteTurnStartParams {
                session: message.session_id.clone(),
                run_id: turn.clone(),
                request_id: turn.clone(),
                client_message_id: turn,
                provider: asked.provider,
                model: asked.model,
                effort: asked.effort,
                location: asked.location,
                instructions: asked.instructions,
                approval_policy: asked.approval_policy,
                prompt: asked.text,
                files: others,
                attachments: images.into_iter().map(|(image, _)| image).collect(),
                sender: message.from_device_id.clone(),
                owner_client: REMOTE_ENGINE_CLIENT,
                host_label: computer_name(),
                project: false,
            })
            .await
            .map_err(|(_, why)| Problem::Refused(why))?;
        if let RemoteTurnStartResult::Dispatched {
            request_id, fut, ..
        } = started
        {
            if let Err(error) = fut.await {
                self.rollback_remote_turn_ledger(&request_id);
                return Err(Problem::Refused(error.to_string()));
            }
            self.complete_remote_turn_ledger(&request_id, json!("started"));
        }
        self.finish_queued(&message.id, None).await
    }

    /// Takes a conversation's message for the desktop app, which runs it like one typed there.
    pub(crate) async fn take_for_app(&self, id: &str) -> Result<Reply, HostError> {
        let nothing = || Ok(Reply::Json(Value::Null.to_string()));
        let messages = self.queued_messages().await.map_err(HostError::from)?;
        let Some(message) = messages
            .iter()
            .find(|message| message.id == id && message.op == CONVERSATION_MESSAGE)
        else {
            return nothing();
        };
        if self.queue.finished(id).is_some() {
            self.finish_queued(id, None).await?;
            return nothing();
        }
        let ready = async {
            let args = self.take_queued(message).await?;
            let signed: Vec<SignedFile> = match args.get("attachments") {
                None | Some(Value::Null) => Vec::new(),
                Some(list) => serde_json::from_value(list.clone())
                    .map_err(|_| refused("This computer can't read that message."))?,
            };
            let mode = match args.get("approval_policy").and_then(Value::as_str) {
                None => None,
                Some(asked) => Some(
                    super::normalize_and_cap_approval_policy(
                        Some(asked),
                        self.host_max_approval_policy(),
                    )
                    .map_err(Problem::Refused)?
                    .id(),
                ),
            };
            let files = self.queued_files(message, &signed).await?;
            Ok(json!({
                "turn": turn_of(id),
                "mode": mode,
                "args": args,
                "files": files
                    .iter()
                    .map(|(file, path)| json!({ "name": file.name, "mime": file.mime, "path": path }))
                    .collect::<Vec<_>>(),
            }))
        };
        match ready.await {
            Ok(message) => Ok(Reply::Json(message.to_string())),
            Err(Problem::Refused(why)) => {
                self.finish_queued(id, Some(&why)).await?;
                nothing()
            }
            Err(later) => Err(later.into()),
        }
    }

    pub(crate) async fn finish_for_app(
        &self,
        id: &str,
        refusal: Option<&str>,
    ) -> Result<Reply, HostError> {
        self.finish_queued(id, refusal).await?;
        Ok(Reply::Done)
    }

    /// Checks a message against the key of the device it came from, then takes it so it can't be cancelled anymore.
    /// Answers with what the device signed.
    async fn take_queued(&self, message: &Queued) -> Result<Value, Problem> {
        let taken = match self.check_queued(message) {
            Ok(args) => {
                let answer = self
                    .realtime
                    .call(&message_path(&message.id, "take"), json!({}))
                    .await?;
                let own = message
                    .from_device_id
                    .eq_ignore_ascii_case(&message.target_device_id);
                if own || answer["two_factor_verified"] == true {
                    Ok(args)
                } else {
                    let why =
                        "Turn on two-factor authentication to send messages from another device.";
                    Err(("two_factor_required", refused(why)))
                }
            }
            Err(problem) => Err(problem),
        };
        let (outcome, detail) = match &taken {
            Ok(_) => ("allowed", ""),
            Err((code, _)) => ("refused", *code),
        };
        self.record_audit(
            &message.from_device_id,
            &message.op,
            &message.session_id,
            outcome,
            detail,
        );
        taken.map_err(|(_, problem)| problem)
    }

    fn check_queued(&self, message: &Queued) -> Result<Value, (&'static str, Problem)> {
        let now = now_secs();
        let request = session::HostRequest {
            request_id: &message.id,
            target_device_id: &message.target_device_id,
            op: &message.op,
            args: message.args.as_bytes(),
            issued_at: now,
        };
        let verified = session::verify_queued_proof(
            &message.proof,
            &request,
            &message.from_jkt,
            now,
            MAX_AGE_SECS,
        )
        .map_err(|_| {
            (
                "invalid_proof",
                refused("The message's signature isn't valid."),
            )
        })?;
        if !self.check_tofu(&message.from_device_id, &verified.jkt) {
            let why = "That device's key changed; confirm it on this computer first.";
            return Err(("device_key_changed", refused(why)));
        }
        let args: Value = serde_json::from_str(&message.args)
            .map_err(|_| ("invalid", refused("This computer can't read that message.")))?;
        // The conversation outside the signature decides the order, so it has to be the signed one.
        if args["session"] != message.session_id.as_str() {
            return Err((
                "invalid",
                refused("The message names another conversation."),
            ));
        }
        Ok(args)
    }

    /// Fetches what was attached. Each file has to be the one the device signed for.
    async fn queued_files(
        &self,
        message: &Queued,
        signed: &[SignedFile],
    ) -> Result<Vec<(Attachment, PathBuf)>, Problem> {
        let mut files = Vec::with_capacity(signed.len());
        for (index, file) in signed.iter().enumerate() {
            if !is_plain_id(&file.id) {
                return Err(refused("An attached file can't be found."));
            }
            let bytes = self
                .realtime
                .download(&format!("/me/queued-attachments/{}", file.id))
                .await?;
            if format!("{:x}", Sha256::digest(&bytes)) != file.sha256 {
                return Err(refused("An attached file isn't the one that was sent."));
            }
            let path = self
                .queue
                .keep_file(message, index, file, &bytes)
                .map_err(|error| Problem::Later(error.to_string()))?;
            let attachment = Attachment {
                name: file.name.clone(),
                mime: Some(file.mime.clone()),
                path: Some(path.to_string_lossy().into_owned()),
                data: None,
            };
            files.push((attachment, path));
        }
        Ok(files)
    }

    /// Tells the server that a message started, or why it never will.
    async fn finish_queued(&self, id: &str, refusal: Option<&str>) -> Result<(), Problem> {
        self.queue
            .finish(id, refusal)
            .map_err(|error| Problem::Later(error.to_string()))?;
        let body = match self.queue.finished(id).flatten() {
            Some(why) => json!({ "refusal": why }),
            None => json!({}),
        };
        self.realtime
            .call(&message_path(id, "finish"), body)
            .await?;
        Ok(())
    }
}

pub(super) fn is_image(attachment: &Attachment) -> bool {
    attachment
        .mime
        .as_deref()
        .is_some_and(|mime| mime.starts_with("image/"))
}

pub(super) fn is_plain_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

#[cfg(all(test, unix))]
#[path = "queued_tests.rs"]
mod tests;

//! The proof beside a chat's change: checks that really ran, pictures, recordings and a checklist. A result comes only
//! from a command Misty ran itself. An agent marks an item done only with a check that passed on the code as it is, and
//! only a person marks one as reviewed.

mod pictures;
mod run;
mod store;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{json, Value};
use tokio::sync::watch;

use super::tools::ToolCall;
use super::{machines, now, text, Caller, RemoteControl, TurnEnd};
use crate::engine::redact::{clip, keep_tail, redact_secrets};
use crate::host::remote::remote_control::random_id;
use crate::tools::ChatWorkAction;
use misty_core::project::path::resolve_workspace_path;
use run::{code_in, Code, Ran};
use store::{ByPerson, Check, Item, Picture};

const USUAL_TIME: u64 = 10 * 60;
const MOST_TIME: u64 = 60 * 60;
const MOST_WORDS: usize = 100;
const MOST_ARGV_BYTES: usize = 32 * 1024;
const MOST_RUNNING: usize = 3;
const MOST_PICTURES: usize = 60;
const MOST_ITEMS: usize = 60;
const LABEL_CHARS: usize = 200;
const REASON_CHARS: usize = 300;
/// What an agent gets of a command's output. All that is kept can be read in the app.
const TOLD_OUTPUT: usize = 12 * 1024;
const PART: u64 = 192 * 1024;
/// How long the state of a folder counts as known, for windows that ask several times in a row.
const CODE_KEPT: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Proofs {
    writing: Mutex<()>,
    /// Checks that run now, by their ID, with the chat they belong to.
    running: Mutex<HashMap<String, (String, watch::Sender<bool>)>>,
    code: Mutex<HashMap<PathBuf, (Instant, Code)>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())
}

/// One running check. When the call that waits for it is given up, it counts as stopped.
struct Running {
    control: Arc<RemoteControl>,
    conversation: String,
    id: String,
}

impl Drop for Running {
    fn drop(&mut self) {
        lock(&self.control.build.proof.running).remove(&self.id);
        // Nothing happens here when the result is already written down.
        let _ = self.control.end_check(
            &self.conversation,
            &self.id,
            "stopped",
            None,
            0,
            ("", false),
        );
        self.control.tell_proof(&self.conversation);
    }
}

/// What to run, and as what it is kept.
struct Wanted {
    kind: String,
    label: String,
    argv: Vec<String>,
    /// From the chat's folder, or empty for the folder itself.
    cwd: String,
    limit: u64,
}

impl Wanted {
    fn from_tool(args: &Value) -> Result<Self, String> {
        let argv: Vec<String> = args["argv"]
            .as_array()
            .ok_or("Name the command to run in argv.")?
            .iter()
            .map(|word| {
                word.as_str()
                    .map(str::to_owned)
                    .ok_or("argv holds words only.")
            })
            .collect::<Result<_, _>>()?;
        let kind = args["checkKind"].as_str().unwrap_or("other");
        if !matches!(kind, "test" | "typecheck" | "lint" | "build" | "other") {
            return Err("checkKind is test, typecheck, lint, build or other.".into());
        }
        let wanted = Self {
            kind: kind.to_owned(),
            label: clip(
                args["label"].as_str().unwrap_or_default().trim(),
                LABEL_CHARS,
            ),
            argv,
            cwd: args["cwd"].as_str().unwrap_or_default().trim().to_owned(),
            limit: args["timeoutSecs"]
                .as_u64()
                .unwrap_or(USUAL_TIME)
                .clamp(1, MOST_TIME),
        };
        wanted.check()?;
        Ok(wanted)
    }

    fn check(&self) -> Result<(), String> {
        let bytes: usize = self.argv.iter().map(String::len).sum();
        if self
            .argv
            .first()
            .is_none_or(|program| program.trim().is_empty())
            || self.argv.len() > MOST_WORDS
            || bytes > MOST_ARGV_BYTES
            || self.argv.iter().any(|word| word.contains('\0'))
        {
            return Err("Name one program and its arguments in argv, each as its own word.".into());
        }
        Ok(())
    }
}

/// A check that has begun: its row, and what stops it.
struct Begun {
    check: Check,
    folder: PathBuf,
    place: PathBuf,
    limit: u64,
    stop: watch::Receiver<bool>,
    running: Running,
}

impl RemoteControl {
    fn tell_proof(&self, conversation: &str) {
        self.tell_build("proof", json!({ "conversation": conversation }));
    }

    /// What a chat's folder holds now.
    async fn code_now(&self, folder: &Path) -> Code {
        let known = lock(&self.build.proof.code)
            .get(folder)
            .filter(|(at, _)| at.elapsed() < CODE_KEPT)
            .map(|(_, code)| code.clone());
        match known {
            Some(code) => code,
            None => self.code_again(folder).await,
        }
    }

    async fn code_again(&self, folder: &Path) -> Code {
        let place = folder.to_owned();
        let code = blocking(move || code_in(&place)).await.unwrap_or_default();
        let mut kept = lock(&self.build.proof.code);
        kept.retain(|_, (at, _)| at.elapsed() < CODE_KEPT);
        kept.insert(folder.to_owned(), (Instant::now(), code.clone()));
        code
    }

    fn proof_folder(&self, conversation: &str) -> Result<PathBuf, String> {
        self.wakes
            .load_chat_wake_context(conversation)?
            .map(|context| PathBuf::from(context.folder.trim()))
            .filter(|folder| folder.is_absolute())
            .ok_or_else(|| "Send this chat a message first, so that it knows its folder.".into())
    }

    async fn shown_proof(&self, conversation: &str) -> Result<Value, String> {
        let proof = self.proof_of(conversation)?;
        if proof.checks.is_empty() && proof.pictures.is_empty() && proof.items.is_empty() {
            return Ok(proof.shown(""));
        }
        let tree = match self.proof_folder(conversation) {
            Ok(folder) => self.code_now(&folder).await.tree,
            Err(_) => String::new(),
        };
        Ok(proof.shown(&tree))
    }

    async fn begin_proof(
        self: &Arc<Self>,
        conversation: &str,
        folder: PathBuf,
        wanted: Wanted,
    ) -> Result<Begun, String> {
        wanted.check()?;
        let place = if wanted.cwd.is_empty() || wanted.cwd == "." {
            folder.clone()
        } else {
            let place = resolve_workspace_path(&folder, &wanted.cwd)
                .map_err(|_| "Choose a folder inside this chat's folder for cwd.")?;
            if !misty_core::files::fs::is_dir(&place) {
                return Err(format!("There is no folder {}.", wanted.cwd));
            }
            place
        };
        let code = self.code_again(&folder).await;
        let label = if wanted.label.is_empty() {
            clip(&redact_secrets(&wanted.argv.join(" ")), LABEL_CHARS)
        } else {
            wanted.label
        };
        let check = Check {
            id: random_id("check_"),
            kind: wanted.kind,
            label,
            argv: wanted.argv,
            cwd: wanted.cwd,
            state: "running".into(),
            exit_code: None,
            seconds: 0,
            commit: code.commit,
            tree: code.tree,
            changed_files: code.changed_files,
            on_machine: self.build.machines.has(conversation),
            started_at: now(),
        };
        let (send, stop) = watch::channel(false);
        {
            let mut running = lock(&self.build.proof.running);
            let of_chat = running
                .values()
                .filter(|(chat, _)| chat == conversation)
                .count();
            if of_chat >= MOST_RUNNING {
                return Err(format!(
                    "{MOST_RUNNING} checks run already. Wait for one of them to end."
                ));
            }
            running.insert(check.id.clone(), (conversation.to_owned(), send));
        }
        // From here on the check is taken out of the list again, whatever happens.
        let running = Running {
            control: self.clone(),
            conversation: conversation.to_owned(),
            id: check.id.clone(),
        };
        self.begin_check(conversation, &check)?;
        self.tell_proof(conversation);
        Ok(Begun {
            check,
            folder,
            place,
            limit: wanted.limit,
            stop,
            running,
        })
    }

    /// Runs a check that has begun, writes its result down and answers with it.
    async fn end_proof(self: &Arc<Self>, begun: Begun) -> Result<Value, String> {
        let Begun {
            check,
            folder,
            place,
            limit,
            mut stop,
            running,
        } = begun;
        let conversation = running.conversation.clone();
        let began = Instant::now();
        let ran = if check.on_machine {
            // Everything a chat with a computer of its own runs, runs there, and nowhere else when it can't.
            let cwd = (!check.cwd.is_empty()).then_some(check.cwd.as_str());
            tokio::select! {
                ran = machines::run_in(self, &conversation, &check.argv, cwd, limit) => ran.map(|ran| {
                    let (output, cut) = keep_tail(&ran.output, run::MOST_OUTPUT);
                    Ran {
                        state: match ran.exit_code {
                            _ if ran.timed_out => "timed_out",
                            Some(0) => "passed",
                            _ => "failed",
                        },
                        exit_code: ran.exit_code,
                        output: output.to_owned(),
                        cut,
                    }
                }),
                () = run::told_to_stop(&mut stop) => Ok(Ran {
                    state: "stopped",
                    exit_code: None,
                    output: String::new(),
                    cut: false,
                }),
            }
        } else {
            run::run(&check.argv, &place, Duration::from_secs(limit), stop).await
        };
        let ran = ran.unwrap_or_else(|why| Ran {
            state: "failed",
            exit_code: None,
            output: why,
            cut: false,
        });
        let seconds = i64::try_from(began.elapsed().as_secs()).unwrap_or(i64::MAX);
        let output = redact_secrets(&ran.output);
        self.end_check(
            &conversation,
            &check.id,
            ran.state,
            ran.exit_code,
            seconds,
            (&output, ran.cut),
        )?;
        let after = self.code_again(&folder).await;
        drop(running);
        let (told, cut) = keep_tail(&output, TOLD_OUTPUT);
        let changed = after.tree != check.tree || check.tree.is_empty();
        Ok(json!({
            "proofId": check.id,
            "state": ran.state,
            "exitCode": ran.exit_code,
            "seconds": seconds,
            "output": told,
            "outputCut": cut || ran.cut,
            "note": if changed {
                "The files in this folder changed while the check ran, so it is already out of date. Run it again."
            } else {
                ""
            },
        }))
    }

    /// Adds to the checklist or updates it, for an agent.
    async fn write_checklist(
        &self,
        conversation: &str,
        folder: &Path,
        args: &Value,
    ) -> Result<(), String> {
        let asked = args["items"].as_array().ok_or("Missing items.")?;
        let proof = self.proof_of(conversation)?;
        let tree = self.code_again(folder).await.tree;
        let mut changed: Vec<Item> = Vec::new();
        for (at, one) in asked.iter().enumerate() {
            for field in one.as_object().ok_or("Each item is an object.")?.keys() {
                if !matches!(
                    field.as_str(),
                    "id" | "label" | "done" | "proofIds" | "skip"
                ) {
                    return Err(if field.starts_with("review") {
                        "Only a person can mark an item as reviewed.".into()
                    } else {
                        format!("An item has no field {field}.")
                    });
                }
            }
            let mut item = match one["id"]
                .as_str()
                .map(str::trim)
                .filter(|id| !id.is_empty())
            {
                Some(id) => changed
                    .iter()
                    .position(|item| item.id == id)
                    .map(|at| changed.remove(at))
                    .or_else(|| proof.items.iter().find(|item| item.id == id).cloned())
                    .ok_or_else(|| format!("There is no item {id} on this checklist."))?,
                None => Item::new(
                    random_id("item_"),
                    String::new(),
                    now().saturating_add(i64::try_from(at).unwrap_or(0)),
                ),
            };
            if let Some(label) = one["label"].as_str() {
                item.label = clip(redact_secrets(label).trim(), LABEL_CHARS);
            }
            if item.label.is_empty() {
                return Err("Give each new item a label that says what has to be true.".into());
            }
            if let Some(ids) = one["proofIds"].as_array() {
                item.proof_ids = ids
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                item.proof_ids.dedup();
                let known = |id: &String| {
                    proof.checks.iter().any(|check| check.id == *id)
                        || proof.pictures.iter().any(|picture| picture.id == *id)
                };
                if let Some(id) = item.proof_ids.iter().find(|id| !known(id)) {
                    return Err(format!("This chat has no proof {id}."));
                }
            }
            if let Some(why) = one["skip"].as_str() {
                item.skipped = clip(redact_secrets(why).trim(), REASON_CHARS);
                if !item.skipped.is_empty() {
                    item.done = false;
                }
            }
            match one["done"].as_bool() {
                Some(true) => {
                    let proven = proof
                        .checks
                        .iter()
                        .any(|check| item.proof_ids.contains(&check.id) && check.proves(&tree));
                    if !proven {
                        return Err(format!(
                            "\"{}\" isn't proven. Name a check in proofIds that passed on the code as it is now.",
                            item.label
                        ));
                    }
                    item.done = true;
                    item.skipped.clear();
                }
                Some(false) => item.done = false,
                None => {}
            }
            changed.push(item);
        }
        let new = changed
            .iter()
            .filter(|item| !proof.items.iter().any(|known| known.id == item.id))
            .count();
        if proof.items.len() + new > MOST_ITEMS {
            return Err(format!("A checklist has up to {MOST_ITEMS} items."));
        }
        self.save_items(conversation, &changed)?;
        self.tell_proof(conversation);
        Ok(())
    }

    async fn add_picture(
        &self,
        conversation: &str,
        folder: PathBuf,
        path: &str,
        label: &str,
    ) -> Result<Picture, String> {
        if self.proof_of(conversation)?.pictures.len() >= MOST_PICTURES {
            return Err(format!(
                "This chat already has {MOST_PICTURES} pictures and recordings. The owner can remove some."
            ));
        }
        let code = self.code_again(&folder).await;
        let id = random_id("picture_");
        let into = self.pictures_folder(conversation)?;
        let (path, name) = (path.to_owned(), id.clone());
        let copied = blocking(move || pictures::copy(&folder, &path, &into, &name)).await??;
        let picture = Picture {
            id,
            label: clip(redact_secrets(label).trim(), LABEL_CHARS),
            media: copied.media.to_owned(),
            bytes: i64::try_from(copied.bytes).unwrap_or(i64::MAX),
            file: copied.file,
            tree: code.tree,
            added_at: now(),
        };
        self.save_picture(conversation, &picture)?;
        self.tell_proof(conversation);
        Ok(picture)
    }

    fn stop_checks(&self, wanted: impl Fn(&str, &str) -> bool) {
        for (id, (conversation, stop)) in lock(&self.build.proof.running).iter() {
            if wanted(id, conversation) {
                let _ = stop.send(true);
            }
        }
    }
}

pub(super) async fn handle(
    control: &Arc<RemoteControl>,
    asked: Value,
    caller: Caller,
) -> Result<Value, String> {
    let conversation = text(&asked, "conversation")?;
    match text(&asked, "ask")? {
        "read" => {}
        "output" => {
            let (text, cut) = control.check_output(conversation, text(&asked, "check_id")?)?;
            return Ok(json!({ "text": text, "cut": cut }));
        }
        "picture" => {
            let id = text(&asked, "picture_id")?;
            let offset = asked["offset"].as_u64().unwrap_or(0);
            let picture = control
                .proof_of(conversation)?
                .pictures
                .into_iter()
                .find(|picture| picture.id == id)
                .ok_or("That picture isn't kept any more.")?;
            let file = control.pictures_folder(conversation)?.join(&picture.file);
            let (bytes, next) = blocking(move || pictures::part(&file, offset, PART)).await??;
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            return Ok(json!({ "data": data, "next": next, "type": picture.media }));
        }
        "run_again" => {
            let id = text(&asked, "check_id")?;
            let check = control
                .proof_of(conversation)?
                .checks
                .into_iter()
                .find(|check| check.id == id)
                .ok_or("That check isn't kept any more.")?;
            let wanted = Wanted {
                kind: check.kind,
                label: check.label,
                argv: check.argv,
                cwd: check.cwd,
                limit: MOST_TIME,
            };
            let folder = control.proof_folder(conversation)?;
            let begun = control.begin_proof(conversation, folder, wanted).await?;
            // The window sees it running, and is told when it ends.
            let this = control.clone();
            control.runtime.spawn(async move {
                if let Err(why) = this.end_proof(begun).await {
                    tracing::warn!(%why, "a check's result couldn't be kept");
                }
            });
        }
        "stop" => {
            let check = text(&asked, "check_id")?;
            control.stop_checks(|id, chat| id == check && chat == conversation);
        }
        "remove" => {
            let gone = text(&asked, "id")?;
            control.stop_checks(|id, chat| id == gone && chat == conversation);
            control.remove_proof(conversation, gone)?;
            control.tell_proof(conversation);
        }
        "review" => {
            let reviewed = asked["reviewed"].as_bool().ok_or("Missing reviewed.")?;
            control.review_item(
                ByPerson::from(&caller),
                conversation,
                text(&asked, "item_id")?,
                reviewed,
            )?;
            control.tell_proof(conversation);
        }
        _ => return Err("This version of Misty doesn't know that.".into()),
    }
    control.shown_proof(conversation).await
}

/// What an agent may do here. There is no `Caller` in it, and so no way to `review_item`.
pub(super) async fn tool(
    control: &Arc<RemoteControl>,
    work: ChatWorkAction,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    let folder = || {
        call.folder
            .clone()
            .ok_or_else(|| "This chat has no folder to run a check in.".to_owned())
    };
    match work {
        ChatWorkAction::ProofRun => {
            let wanted = Wanted::from_tool(call.args)?;
            let begun = control
                .begin_proof(call.conversation, folder()?, wanted)
                .await?;
            control.end_proof(begun).await
        }
        ChatWorkAction::ProofAdd => {
            let (path, label) = (text(call.args, "path")?, text(call.args, "label")?);
            let picture = control
                .add_picture(call.conversation, folder()?, path, label)
                .await?;
            Ok(json!({ "proofId": picture.id, "type": picture.media, "bytes": picture.bytes }))
        }
        ChatWorkAction::ProofChecklist => {
            control
                .write_checklist(call.conversation, &folder()?, call.args)
                .await?;
            control.shown_proof(call.conversation).await
        }
        ChatWorkAction::ProofRead => control.shown_proof(call.conversation).await,
        _ => Err("This version of Misty doesn't know that.".into()),
    }
}

/// Goes on with what was under way when the program last stopped. A command ended with the program that ran it.
pub(super) fn keep(control: &Arc<RemoteControl>) {
    if let Err(why) = control.end_lost_checks() {
        tracing::warn!(%why, "checks of an earlier start couldn't be ended");
    }
}

pub(super) fn turn_ended(control: &Arc<RemoteControl>, ended: &TurnEnd<'_>) {
    // A stopped turn takes the checks its agent waits for with it.
    if ended.state == "stopped" {
        control.stop_checks(|_, chat| chat == ended.conversation);
    }
    // What the turn changed may have made its proof stale, so windows look again.
    control.tell_proof(ended.conversation);
}

//! The workflows of the Automations page, run by the background program. The `workflows` crate has them; this gives it
//! the person's agents, the sealed store for its secrets and a way to tell the open windows.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use crate::engine::bot_lockdown::BotLockdownConfig;
use crate::engine::EngineKind;
use crate::host::bots::bot_card::VerifiedBotCard;
use crate::host::build::new_chats::{NewChat, StartedBy};
use crate::host::build::{own_family, OwnTurn, TurnEnd};
use crate::host::runs::run_family::NoRun;
use crate::host::runs::wakes::{WakeKind, WakeSources};
use crate::workflows::{
    Asked, BotReply, BotRunning, BotStart, BotsFuture, ChatEnded, ChatMade, ChatStart, NoStart,
    Outside, Starting, TurnState, Workflows,
};
use misty_core::project::git::Repo;
use misty_core::protocol::{
    AuthState, HostError, HostEvent, NotificationSeverity, Reply, WorktreeRequest,
};
use serde_json::{json, Value};

use super::queued::Problem;
use super::{
    computer_name, random_id, turn_end, BotTurnExtra, RemoteControl, RemoteTurnStartParams,
    RemoteTurnStartResult, REMOTE_ENGINE_CLIENT,
};

/// Where the secrets and accounts of workflows are sealed.
const SECRETS: &str = "misty.workflows";

#[derive(Default)]
pub(crate) struct Hosted(pub(crate) OnceLock<Workflows>);

struct Computer(Weak<RemoteControl>);

impl Computer {
    fn control(&self) -> Result<Arc<RemoteControl>, String> {
        self.0.upgrade().ok_or_else(|| "Misty is closing.".into())
    }
}

/// The signed-in agents that answer without tools or files of their own.
fn ready(control: &RemoteControl) -> Vec<EngineKind> {
    let mut agents = signed_in(control);
    agents.retain(|kind| BotLockdownConfig::supports(*kind));
    agents
}

/// The agents a Build chat can have here: every one that is installed and not signed out.
fn signed_in(control: &RemoteControl) -> Vec<EngineKind> {
    let agents = control.providers.probe(&computer_name(), false);
    EngineKind::ALL
        .into_iter()
        .filter(|kind| {
            agents.iter().any(|agent| {
                agent.id == kind.id()
                    && agent.installed
                    && !matches!(agent.auth_state, AuthState::SignedOut | AuthState::Expired)
            })
        })
        .collect()
}

/// What other people wrote is never the owner's words, whatever the workflow says about it.
fn from_outside(outside: &[String]) -> WakeSources {
    WakeSources {
        taint_outside: true,
        labels: outside.to_vec(),
        outside: outside.to_vec(),
        ..WakeSources::default()
    }
}

/// Makes the worktree a chat works in, next to the others of its repository. One that is there already is taken.
#[allow(
    clippy::disallowed_methods,
    reason = "looks at a folder the owner opened in Misty and at the worktree made in it"
)]
fn worktree(control: &RemoteControl, chat: &ChatStart) -> Result<(PathBuf, PathBuf), NoStart> {
    let asked = Path::new(&chat.folder);
    let folder = match control.project_bridge.folders.open(asked) {
        Ok(folder) => folder,
        // A drive can be plugged in again.
        Err((_, _)) if !asked.exists() => {
            return Err(NoStart::Later(format!(
                "{} isn't there right now.",
                chat.folder
            )))
        }
        Err(_) => {
            return Err(NoStart::Never(format!(
                "{} isn't open in Misty on this computer. Open it in Build first.",
                chat.folder
            )))
        }
    };
    let (root, _) = crate::host::projects::git::repository(&folder).map_err(|_| {
        NoStart::Never(format!(
            "{} isn't a Git repository Misty can work in. The agent needs a copy of its own there.",
            chat.folder
        ))
    })?;
    let place = root.join(".worktrees").join(&chat.branch);
    let within = folder
        .strip_prefix(&root)
        .unwrap_or(Path::new(""))
        .to_path_buf();
    if place.is_dir() {
        // The start was cut off after this. The name is made for this one chat, so it is its own.
        let theirs = Repo::read(&place).ok().and_then(|repo| repo.branch());
        return if theirs.as_deref() == Some(chat.branch.as_str()) {
            Ok((folder, place.join(within)))
        } else {
            Err(NoStart::Never(format!(
                "{} is something else already.",
                place.display()
            )))
        };
    }
    let base = match chat.base.trim() {
        "" => None,
        base => {
            let base = misty_core::project::path::check_git_ref_arg(base, "branch name")
                .map_err(NoStart::Never)?;
            if base.contains([':', '*', '?', '[', '~', '^']) {
                return Err(NoStart::Never("Invalid branch name.".into()));
            }
            let repo = Repo::write_files(&root).map_err(NoStart::Later)?;
            repo.run()
                .person_remote()
                .args(["fetch", "--no-tags", "origin"])
                .arg(format!("+refs/heads/{base}:refs/remotes/origin/{base}"))
                .run()
                .map_err(|error| {
                    NoStart::Later(format!(
                        "{base} couldn't be fetched. {}",
                        error.plain(Some("origin"))
                    ))
                })?;
            Some(format!("origin/{base}"))
        }
    };
    let made = crate::host::projects::git::Worktrees::default().handle_within(
        WorktreeRequest::Add {
            repo: root.clone(),
            branch: Some(chat.branch.clone()),
            new_branch: true,
            base,
            path: Some(place.clone()),
        },
        None,
    );
    made.map_err(|error| NoStart::Later(error.to_string()))?;
    // A setup script runs only when the owner has allowed it for this repository.
    if let Err(why) = misty_core::project::repo_scripts::apply_worktree_create_hooks(&root, &place)
    {
        tracing::info!(%why, "a worktree was made without its setup script");
    }
    Ok((folder, place.join(within)))
}

fn start_chat(control: &Arc<RemoteControl>, chat: &ChatStart) -> Result<ChatMade, NoStart> {
    if control.account_id().is_empty() {
        return Err(NoStart::Later("Sign in to Misty first.".into()));
    }
    let agents = signed_in(control);
    let engine = if chat.agent.is_empty() {
        agents.first().copied()
    } else {
        agents.into_iter().find(|kind| kind.id() == chat.agent)
    };
    let engine = engine.ok_or_else(|| {
        NoStart::Later("The agent it needs isn't signed in on this computer.".into())
    })?;
    let (folder, checkout) = worktree(control, chat)?;
    let new = NewChat {
        id: chat.id.clone(),
        title: chat.title.clone(),
        engine: engine.id().to_owned(),
        model: chat.model.clone(),
        effort: String::new(),
        mode: chat.mode.clone(),
        folder: folder.to_string_lossy().into_owned(),
        checkout: checkout.to_string_lossy().into_owned(),
        branch: chat.branch.clone(),
        base_branch: chat.base.clone(),
        parent: String::new(),
        started_by: StartedBy::Automation,
        instructions: String::new(),
        space_ids: Vec::new(),
    };
    control
        .start_build_chat(
            &new,
            WakeKind::ServiceMessage,
            &chat.key,
            &chat.work,
            from_outside(&chat.outside),
        )
        .map_err(NoStart::Later)?;
    Ok(ChatMade {
        branch: chat.branch.clone(),
    })
}

/// The last thing the agent said in a turn, read from what the program keeps of it.
fn last_answer(control: &RemoteControl, run_id: &str) -> String {
    use crate::engine::items::ItemBody;
    use crate::engine::output::EngineOutput;
    let Some(journal) = control.runs.journal().holding(run_id) else {
        return String::new();
    };
    let (mut answer, mut inner) = (String::new(), String::new());
    for (_, output) in journal.outputs_since(0) {
        // Most lines are small steps of a text that comes whole at its end.
        if !output.contains(run_id) {
            continue;
        }
        if let Ok(EngineOutput::ItemUpserted(item)) = serde_json::from_str(&output) {
            if item.turn_id.as_str() != run_id {
                continue;
            }
            // What an agent it started said is not its own answer.
            let kept = if item.parent_id.is_some() {
                &mut inner
            } else {
                &mut answer
            };
            if let ItemBody::AssistantMessage { text, .. } = &item.body {
                if !text.trim().is_empty() {
                    kept.clone_from(text);
                }
            }
        }
    }
    if answer.is_empty() {
        inner
    } else {
        answer
    }
}

/// How long a workflow's Bot block waits for its Bot to finish another job.
const BOT_WAIT_MAX: Duration = Duration::from_secs(6 * 60 * 60);
const BOT_WAIT_POLL: Duration = if cfg!(test) {
    Duration::from_millis(50)
} else {
    Duration::from_secs(15)
};
const BOT_START_RETRIES: [Duration; 3] = [
    Duration::from_secs(30),
    Duration::from_secs(2 * 60),
    Duration::from_secs(10 * 60),
];

fn bot_session_of(card: &VerifiedBotCard) -> String {
    match card.thread_id.trim() {
        "" => format!("bot:{}", card.bot_id),
        thread => thread.to_owned(),
    }
}

fn may_pass_bot(code: &str) -> bool {
    matches!(
        code,
        "unavailable" | "memory_load_failed" | "card_unavailable" | "failed"
    )
}

async fn start_bot_patiently<T, F, Fut>(mut start: F) -> Result<T, NoRun>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, NoRun>>,
{
    let asked = Instant::now();
    let mut delays = BOT_START_RETRIES.into_iter();
    loop {
        let wait = match start().await {
            Ok(started) => return Ok(started),
            Err(("bot_busy", why)) if asked.elapsed() >= BOT_WAIT_MAX => {
                return Err(("bot_busy", why));
            }
            Err(("bot_busy", _)) => BOT_WAIT_POLL,
            Err(refused) if !may_pass_bot(refused.0) => return Err(refused),
            Err(refused) => match delays.next() {
                Some(delay) => delay,
                None => return Err(refused),
            },
        };
        tokio::time::sleep(wait).await;
    }
}

async fn run_workflow_bot(control: &Arc<RemoteControl>, bot: BotStart) -> Result<BotReply, String> {
    if control.account_id().is_empty() {
        return Err("Sign in to Misty first.".into());
    }
    let own_device = control.own_device_id();
    if own_device.is_empty() {
        return Err("This computer is not connected to Misty yet.".into());
    }
    let bot_id = bot.bot_id.trim().to_owned();
    if bot_id.is_empty() {
        return Err("Choose a Bot first.".into());
    }
    let card = start_bot_patiently(|| async {
        control
            .fetch_verified_card("", Some(&bot_id), None)
            .await
            .map_err(|problem| match problem {
                Problem::Later(why) => ("card_unavailable", why),
                Problem::Refused(why) => ("card_refused", why),
            })
    })
    .await
    .map_err(|(_, why)| why)?;
    if card.default_device_id.as_deref() != Some(own_device.as_str()) {
        return Err("This Bot lives on another computer.".into());
    }
    let session = bot_session_of(&card);
    let run_id = random_id("job");
    let policy = match card.permission_mode {
        crate::tools::PermissionMode::Bypass => "full_access",
        crate::tools::PermissionMode::ApprovedAhead => "accept_edits",
        crate::tools::PermissionMode::Ask => "supervised",
    };
    let (sink, mut hears) = control.hear_session(&session);
    let begin = || async {
        let params = RemoteTurnStartParams {
            session: session.clone(),
            run_id: run_id.clone(),
            request_id: run_id.clone(),
            client_message_id: run_id.clone(),
            provider: card.provider.clone(),
            model: card.model.clone(),
            effort: None,
            location: None,
            instructions: card.instructions.clone(),
            approval_policy: Some(policy.to_owned()),
            prompt: bot.prompt.clone(),
            prompt_prefix: None,
            reset_session: false,
            attachments: Vec::new(),
            files: Vec::new(),
            sender: format!("workflow:{}", bot.run_id),
            owner_client: REMOTE_ENGINE_CLIENT,
            host_label: computer_name(),
            project: false,
            approved_here: false,
            verified_card: Some(card.clone()),
            bot_id: Some(card.bot_id.clone()),
            origin_kind: "automation".to_owned(),
        };
        let extra = BotTurnExtra {
            initial_sources: bot.outside.then(|| WakeSources {
                taint_outside: true,
                labels: vec!["workflow".into()],
                outside: vec!["workflow".into()],
                ..WakeSources::default()
            }),
            ..BotTurnExtra::default()
        };
        let started = control.start_bot_turn_with_extra(params, extra).await?;
        let RemoteTurnStartResult::Dispatched {
            request_id, fut, ..
        } = started
        else {
            return Ok(());
        };
        match fut.await {
            Ok(_) => {
                control.complete_remote_turn_ledger(&request_id, json!("started"));
                Ok(())
            }
            Err(error) => {
                control.rollback_remote_turn_ledger(&request_id);
                Err(("failed", error.to_string()))
            }
        }
    };
    if let Err((_, why)) = start_bot_patiently(begin).await {
        control.clients.remove_broadcast_sink(sink);
        control.end_failed_start(&card.bot_id, &run_id, &why).await;
        return Err(why);
    }
    let (outcome, reply, error) = turn_end(&run_id, &mut hears).await;
    control.clients.remove_broadcast_sink(sink);
    match outcome {
        "failed" => Err(error.unwrap_or_else(|| "The Bot run failed.".into())),
        "canceled" => Err(error.unwrap_or_else(|| "The Bot run was stopped.".into())),
        _ => Ok(BotReply {
            answer: reply,
            bot_id: card.bot_id,
            chat_id: session,
        }),
    }
}

impl Outside for Computer {
    fn ask<'a>(
        &'a self,
        agent: &'a str,
        model: &'a str,
        rules: &'a str,
        text: String,
    ) -> Asked<'a> {
        Box::pin(async move {
            let control = self.control()?;
            let found = {
                let control = Arc::clone(&control);
                tokio::task::spawn_blocking(move || ready(&control))
                    .await
                    .map_err(|error| error.to_string())?
            };
            let engine = if agent.is_empty() {
                found.first().copied()
            } else {
                found.into_iter().find(|kind| kind.id() == agent)
            };
            let engine = engine.ok_or(if agent.is_empty() {
                "No agent is signed in on this computer. Sign in to Claude Code or Codex first."
            } else {
                "The agent it asks isn't signed in on this computer."
            })?;
            let model = match (model, engine) {
                ("", EngineKind::Claude) => "sonnet",
                (model, _) => model,
            };
            let (answer, _) = control.ask_quietly(engine, model, rules, text).await?;
            Ok((answer, engine.display_name().to_owned()))
        })
    }

    fn agents(&self) -> Value {
        let found = self.control().map(|control| ready(&control));
        found
            .unwrap_or_default()
            .into_iter()
            .map(|kind| json!({ "id": kind.id(), "name": kind.display_name() }))
            .collect()
    }

    fn bots(&self) -> BotsFuture<'_> {
        Box::pin(async move {
            let Ok(control) = self.control() else {
                return json!([]);
            };
            control.local_bots_for_workflows().await
        })
    }

    fn run_bot(&self, bot: BotStart) -> BotRunning<'_> {
        Box::pin(async move {
            let control = self.control()?;
            run_workflow_bot(&control, bot).await
        })
    }

    fn next_time(&self, cron: &str, timezone: &str, after: i64) -> Result<Option<i64>, String> {
        crate::host::bots::cron::check(cron, timezone)?;
        let after = u64::try_from(after).unwrap_or(0);
        Ok(crate::host::bots::cron::next_time(cron, timezone, after)
            .and_then(|next| next.try_into().ok()))
    }

    fn secret(&self, name: &str) -> Option<String> {
        misty_core::storage::keychain::load(SECRETS, name)
            .ok()
            .flatten()
    }

    fn set_secret(&self, name: &str, value: Option<&str>) -> Result<(), String> {
        match value {
            Some(value) => misty_core::storage::keychain::store(SECRETS, name, value),
            None => misty_core::storage::keychain::delete(SECRETS, name),
        }
        .map_err(|error| error.to_string())
    }

    fn tell(&self, event: Value) {
        if let Ok(control) = self.control() {
            let changed = (event["kind"] == "changed").then(|| event["what"].clone());
            let event = event.to_string();
            control.clients.tell_apps(&HostEvent::Workflows { event });
            if let Some(what) = changed {
                control.tell_build("triggers", json!({ "type": "changed", "what": what }));
            }
        }
    }

    fn folders(&self) -> Value {
        let open = self
            .control()
            .map(|control| control.project_bridge.folders.workspaces());
        open.unwrap_or_default()
            .iter()
            .filter_map(|path| {
                Some(json!({ "path": path.to_str()?, "name": path.file_name()?.to_str()? }))
            })
            .collect()
    }

    fn start_chat(&self, chat: ChatStart) -> Starting<'_> {
        Box::pin(async move {
            let control = self.control().map_err(NoStart::Later)?;
            tokio::task::spawn_blocking(move || start_chat(&control, &chat))
                .await
                .map_err(|error| NoStart::Later(error.to_string()))?
        })
    }

    fn turn_family(&self, chat: &str, key: &str) -> String {
        own_family(chat, WakeKind::ServiceMessage, key)
    }

    fn steer_chat(
        &self,
        chat: &str,
        key: &str,
        message: &str,
        outside: &[String],
    ) -> Result<(), String> {
        self.control()?
            .give_turn(OwnTurn {
                conversation: chat.to_owned(),
                kind: WakeKind::ServiceMessage,
                key: key.to_owned(),
                facts: message.to_owned(),
                sources: from_outside(outside),
            })
            .map(drop)
    }

    fn turn_state(&self, chat: &str, family: &str) -> TurnState {
        let Ok(control) = self.control() else {
            return TurnState::Working;
        };
        if control.wakes.has_waiting(chat, family) || control.is_target_busy(chat) {
            TurnState::Working
        } else if control.wakes.is_family_stopped(family) {
            TurnState::Stopped
        } else {
            TurnState::Quiet
        }
    }

    fn notify(&self, title: &str, text: &str) {
        if let Ok(control) = self.control() {
            if control.clients.apps() == 0 {
                control.runs.notices().asked_by_app_with_severity(
                    title,
                    text,
                    "/",
                    None,
                    NotificationSeverity::NeedsAction,
                );
            }
        }
    }
}

/// What a window and the owner's other devices may ask about what starts by itself. None of it shows a key.
const TRIGGER_ASKS: [&str; 18] = [
    "triggers",
    "missed",
    "missed.run",
    "missed.dismiss",
    "missed.restore",
    "drafts",
    "draft.send",
    "draft.drop",
    "draft.restore",
    "places",
    "place.set",
    "questions",
    "answer",
    "pause",
    "folders",
    "bots",
    "accounts",
    "runs",
];

impl RemoteControl {
    /// Periodically delivers pending wakes and re-checks reconfirmed Bots after Stop all Bots.
    pub(super) fn spawn_wake_poller(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(30));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let Some(this) = weak.upgrade() else { break };
                if this.realtime.status().connected
                    && !this.own_device_id().is_empty()
                    && this.device_trust.bots_halted()
                {
                    this.look_for_confirmed_bots().await;
                }
                this.deliver_waiting();
            }
        });
    }

    async fn look_for_confirmed_bots(&self) {
        let Ok(answer) = self.realtime.get("/me/bots").await else {
            return;
        };
        for bot in answer["bots"].as_array().into_iter().flatten() {
            let id = bot["id"].as_str().unwrap_or_default();
            let confirmed = bot["requires_reconfirm"] != true
                && self
                    .card_verifier
                    .is_new(id, bot["card_version"].as_i64().unwrap_or(0));
            if !id.is_empty() && confirmed && self.device_trust.bot_halted(id) {
                if let Err(Problem::Later(why) | Problem::Refused(why)) =
                    self.fetch_verified_card("", Some(id), None).await
                {
                    tracing::debug!(bot = %id, %why, "a Bot stays stopped");
                }
            }
        }
    }

    /// Lists non-archived Bots hosted on this computer, for the Automations `bot` block picker.
    pub(crate) async fn local_bots_for_workflows(&self) -> Value {
        let own_device = self.own_device_id();
        if own_device.is_empty() {
            return json!([]);
        }
        let Ok(raw) = self.realtime.get("/me/bots").await else {
            return json!([]);
        };
        let list: Vec<Value> = raw["bots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|bot| {
                bot["archived_at"].is_null()
                    && bot["default_device_id"].as_str() == Some(own_device.as_str())
            })
            .filter_map(|bot| {
                let id = bot["id"].as_str()?.trim();
                let name = bot["name"].as_str().unwrap_or(id).trim();
                if id.is_empty() {
                    return None;
                }
                Some(json!({ "id": id, "name": name }))
            })
            .collect();
        json!(list)
    }

    /// Opens the workflows of this account, so their schedules run with no window open.
    pub(super) fn keep_workflows(self: &Arc<Self>) {
        let computer = Arc::new(Computer(Arc::downgrade(self)));
        let _entered = self.runtime.enter();
        match Workflows::open(&self.host_dir.join("workflows"), computer) {
            Ok(opened) => {
                let _ = self.workflows.0.set(opened);
            }
            Err(why) => tracing::warn!(%why, "the workflows couldn't be opened"),
        }
    }

    /// Answers one question of the Automations page.
    pub(crate) async fn handle_workflows(&self, ask: &str) -> Result<Reply, HostError> {
        let asked = serde_json::from_str(ask)
            .map_err(|error| HostError::Failed(format!("That can't be read: {error}")))?;
        let workflows = self.workflows.0.get();
        let workflows = workflows
            .ok_or_else(|| HostError::Failed("The workflows couldn't be opened.".into()))?;
        let answer = workflows.handle(asked).await.map_err(HostError::Failed)?;
        Ok(Reply::Json(answer.to_string()))
    }

    /// Answers one question about what starts by itself, from a window or another device of the owner's.
    pub(crate) async fn handle_triggers(&self, asked: Value) -> Result<Value, String> {
        let workflows = self
            .workflows
            .0
            .get()
            .ok_or("The workflows couldn't be opened.")?;
        let ask = asked["ask"].as_str().unwrap_or_default().to_owned();
        let id = asked["id"].clone();
        match ask.as_str() {
            "workflows" => workflows.handle(json!({ "do": "overview" })).await,
            "run" => {
                workflows
                    .handle(json!({ "do": "run", "id": id, "live": true }))
                    .await
            }
            "remove" => {
                workflows
                    .handle(json!({ "do": "undeploy", "id": id }))
                    .await
            }
            "create" => {
                let workflow = asked["workflow"].clone();
                let id = workflow["id"].clone();
                // Something new never takes the place of a workflow that is there.
                if workflows
                    .handle(json!({ "do": "get", "id": id }))
                    .await
                    .is_ok()
                {
                    return Err("That workflow is there already.".into());
                }
                workflows
                    .handle(json!({ "do": "save", "workflow": workflow }))
                    .await?;
                match workflows.handle(json!({ "do": "deploy", "id": id })).await {
                    Ok(_) => Ok(json!({ "id": id, "live": true, "why": null })),
                    // It is kept as a draft with what it still needs.
                    Err(why) => Ok(json!({ "id": id, "live": false, "why": why })),
                }
            }
            known if TRIGGER_ASKS.contains(&known) => {
                let mut asked = asked;
                asked["do"] = json!(known);
                workflows.handle(asked).await
            }
            _ => Err("This version of Misty doesn't know that.".into()),
        }
    }

    /// A chat's turn is over. A workflow that waits for it goes on, and one that listens for finished chats starts.
    pub(crate) fn workflow_chat_ended(self: &Arc<Self>, ended: &TurnEnd<'_>) {
        let Some(workflows) = self.workflows.0.get().cloned() else {
            return;
        };
        let control = Arc::clone(self);
        let mut over = ChatEnded {
            chat: ended.conversation.to_owned(),
            run: ended.run_id.to_owned(),
            family: ended.family.to_owned(),
            state: ended.state.to_owned(),
            answer: String::new(),
            folder: String::new(),
        };
        self.runtime.spawn_blocking(move || {
            if !workflows.follows(&over.chat) {
                return;
            }
            over.answer = last_answer(&control, &over.run);
            if let Ok(Some(context)) = control.wakes.load_chat_wake_context(&over.chat) {
                over.folder = context.folder;
            }
            workflows.chat_ended(&over);
        });
    }

    pub(crate) fn secret_allowed_domains(&self, name: &str) -> Vec<String> {
        self.workflows
            .0
            .get()
            .map(|wf| wf.secret_allowed_domains(name))
            .unwrap_or_default()
    }
}

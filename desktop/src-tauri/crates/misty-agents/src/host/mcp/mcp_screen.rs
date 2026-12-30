//! A Bot's own computer, as its tools use it: started when a job first needs it, and looked at and worked on through
//! the eight `screen` tools.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::tools::{CallerKind, HostAction, ScreenHostAction};
use serde_json::{json, Value};

use super::{
    now_iso, report_progress, wait_caller_gone, DispatchOutput, HostMcpRun, HostMcpServer,
    ImageAttachment, InternalApprovalOutcome, OwnerQuestion, Patience, PROGRESS_HEARTBEAT,
};
use crate::host::bots::bot_jobs::{ActiveBotJob, RecordedFact};
use crate::host::bots::bot_machine::{BotComputer, BotKey, InUse};
use crate::host::bots::bot_screen::{Allowed, ScreenMemory};
use crate::host::build::machines;
use crate::host::mcp::mcp_call::{change_sent, note_unreachable};
use crate::host::projects::job_copy::command_root;
use crate::host::remote::remote_control::kept_files;

/// How long a job waits for its owner when the Bot's computer doesn't start. The agent gives up on a call after ten
/// minutes, and trying to start took some of them.
const OWNER_WAIT: Duration = Duration::from_secs(4 * 60);

impl HostMcpServer {
    /// The Bot's own computer, when its signed card says that it has one.
    fn bot_computer(&self, config: &HostMcpRun) -> Result<Option<BotComputer>, String> {
        if !config.card.own_computer || config.caller == CallerKind::OrdinaryChat {
            return Ok(None);
        }
        let control = self.control()?;
        Ok(Some(BotComputer {
            machines: control.machines().clone(),
            bot: BotKey {
                account: control.account_id(),
                bot_id: config.bot_id.clone(),
            },
            hosts: config.card.allowed_network_hosts.clone(),
        }))
    }

    /// Starts the Bot's computer for this job. When it doesn't start, the owner hears why and the job waits. Nothing
    /// ever runs on the owner's computer instead.
    pub(super) async fn ready_computer(
        &self,
        config: &HostMcpRun,
    ) -> Result<Option<(BotComputer, InUse)>, String> {
        let Some(computer) = self.bot_computer(config)? else {
            return Ok(None);
        };
        loop {
            report_progress("Getting the Bot's own computer ready...").await;
            let started = {
                let starting = computer.using();
                tokio::pin!(starting);
                let mut ticker = tokio::time::interval(PROGRESS_HEARTBEAT);
                ticker.tick().await;
                loop {
                    tokio::select! {
                        started = &mut starting => break started,
                        // A stopped job doesn't wait on for a computer. One that is starting goes on, and turns off
                        // when nobody uses it.
                        () = wait_caller_gone() => return Err("This was stopped.".into()),
                        _ = ticker.tick() => {
                            report_progress("Still getting the Bot's own computer ready...").await;
                        }
                    }
                }
            };
            let why = match started {
                Ok(used) => return Ok(Some((computer, used))),
                Err(why) if why.code == "stopped" => return Err(why.message),
                Err(why) => why.message,
            };
            tracing::warn!(bot_id = %config.bot_id, %why, "a Bot's own computer didn't start");
            let question = OwnerQuestion {
                kind: "approval".into(),
                action: "screen.start".into(),
                summary: format!("Try to start this Bot's own computer again. {why}"),
                details: json!({}),
                audience: "owner".into(),
                taint_sources: Vec::new(),
                page: String::new(),
                rule: String::new(),
                space_id: String::new(),
                place: String::new(),
            };
            let call_id = crate::host::remote::remote_control::random_id("qcomputer_");
            let patience = Patience {
                wait: self.approval_wait_or_sign_in(OWNER_WAIT),
                later: None,
            };
            report_progress("Waiting for the owner: the Bot's own computer didn't start...").await;
            match self
                .ask_owner_internal(config, &call_id, &question, patience)
                .await
            {
                InternalApprovalOutcome::AllowedOnce(_)
                | InternalApprovalOutcome::AllowedRun(_)
                | InternalApprovalOutcome::AllowedAlways(_) => {}
                InternalApprovalOutcome::Cancelled => return Err("This was stopped.".into()),
                InternalApprovalOutcome::Refused(_)
                | InternalApprovalOutcome::TimedOut { .. }
                | InternalApprovalOutcome::Unavailable(_) => {
                    self.record_fact_public(
                        config,
                        RecordedFact {
                            id: String::new(),
                            at: now_iso(),
                            kind: "refused".into(),
                            summary: "The Bot's own computer didn't start".into(),
                            exit_code: None,
                            passed: Some(false),
                            url: None,
                            details: Some(why.clone()),
                            data: None,
                        },
                    );
                    note_unreachable();
                    return Err(format!(
                        "This Bot's own computer didn't start: {why} Nothing was run, and nothing runs on the owner's computer instead. End the job and say so."
                    ));
                }
            }
        }
    }

    /// Before the job's files are read here, brings back what the Bot's apps saved. What is shown to the owner as the
    /// change, or leaves this computer, has to be complete. The other calls go on without.
    pub(super) async fn bring_back_files(
        &self,
        config: &HostMcpRun,
        action: HostAction,
    ) -> Result<(), String> {
        let whole = matches!(
            action,
            HostAction::CommandDiff | HostAction::ForgeBranchPush | HostAction::ForgePrCreateDraft
        );
        let reads = matches!(
            action,
            HostAction::FilesList
                | HostAction::FilesRead
                | HostAction::FilesWrite
                | HostAction::FilesEdit
                | HostAction::FilesMove
                | HostAction::FilesTrash
                | HostAction::FilesExtra(_)
        );
        if reads && config.caller == CallerKind::OrdinaryChat && config.card.own_computer {
            // A server there may have written files since the last command.
            machines::before_files(&self.control()?, config.session_id.trim()).await;
            return Ok(());
        }
        let Some(job) = config.active_job.as_ref().filter(|_| whole || reads) else {
            return Ok(());
        };
        // Only a job that used the screen has files to bring back. Every other one goes on as it always did.
        if super::lock(job).door.is_none() {
            return Ok(());
        }
        match self.control()?.bring_back_files(&config.bot_id, job).await {
            Err(why) if whole => Err(format!(
                "What changed on the Bot's own computer couldn't be brought back, so nothing was done: {why}"
            )),
            Err(why) => {
                tracing::warn!(%why, "what a Bot's apps saved couldn't be brought back");
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    pub(super) async fn exec_screen(
        &self,
        config: &HostMcpRun,
        action: ScreenHostAction,
        args: &Value,
    ) -> Result<DispatchOutput, String> {
        if config.caller == CallerKind::OrdinaryChat {
            return self
                .exec_chat_screen(config, action, args)
                .await
                .map_err(|why| machines::for_chat(&why));
        }
        let job = config
            .active_job
            .clone()
            .ok_or("Only a job of a Bot has a screen.")?;
        // What isn't allowed is said before the computer starts.
        if action == ScreenHostAction::Open {
            ScreenMemory::open(args, &config.card.allowed_network_hosts)?;
        }
        let Some((_, computer)) = self.ready_computer(config).await? else {
            return Err("This Bot has no computer of its own.".into());
        };
        computer
            .keep_door(&mut lock(&job).door, &config.card.allowed_network_hosts)
            .map_err(|why| why.message)?;
        let root =
            command_root(&self.job_scratch_dir(config)?).map_err(|error| error.to_string())?;
        let desk = Desk {
            always: kept_files(&root).await?,
            root,
            computer,
            hosts: config.card.allowed_network_hosts.clone(),
            seen_by: SeenBy::Job(job),
        };
        self.work_at(config, &desk, action, args).await
    }

    /// The same screen tools for a chat with a computer of its own.
    async fn exec_chat_screen(
        &self,
        config: &HostMcpRun,
        action: ScreenHostAction,
        args: &Value,
    ) -> Result<DispatchOutput, String> {
        let control = self.control()?;
        let conversation = config.session_id.trim();
        if !config.card.own_computer || !control.build.machines.has(conversation) {
            return Err("This chat has no computer of its own.".into());
        }
        let mut seat = self.seat_of(&control, conversation).await?;
        let address = args["address"].as_str().unwrap_or_default().trim();
        if action == ScreenHostAction::Open && !address.is_empty() {
            if let Some(host) = closed_host(address, &seat.hosts)? {
                match self
                    .ask_address(config, &host, Vec::new(), OWNER_WAIT)
                    .await
                {
                    Ok(always) => {
                        machines::open_address(&control, conversation, &host, always)?;
                        seat = self.seat_of(&control, conversation).await?;
                    }
                    Err(why) => {
                        return Err(format!("{host} stays closed: {why}. Nothing was opened."));
                    }
                }
            }
        }
        let desk = Desk {
            root: seat.root,
            always: Vec::new(),
            computer: seat.computer,
            hosts: seat.hosts,
            seen_by: SeenBy::Chat(seat.chat),
        };
        self.work_at(config, &desk, action, args).await
    }

    async fn seat_of(
        &self,
        control: &Arc<crate::host::remote::remote_control::RemoteControl>,
        conversation: &str,
    ) -> Result<machines::ScreenSeat, String> {
        Self::while_waiting(
            machines::screen_of(control, conversation),
            "Getting this chat's computer ready...",
        )
        .await?
    }

    /// Waits for something long and says so to the agent. Whoever hangs up lets go of it.
    pub(crate) async fn while_waiting<T>(
        work: impl std::future::Future<Output = T>,
        words: &str,
    ) -> Result<T, String> {
        tokio::pin!(work);
        let mut ticker = tokio::time::interval(PROGRESS_HEARTBEAT);
        loop {
            tokio::select! {
                done = &mut work => return Ok(done),
                () = wait_caller_gone() => return Err("This was stopped.".into()),
                _ = ticker.tick() => report_progress(words).await,
            }
        }
    }

    /// Asks the chat's owner about one address its computer tried to reach. This is a question of its own in every
    /// mode: a yes to a command never opens an address. Answers whether it is for the whole project from now on, and
    /// an error says why the address stays closed.
    pub(crate) async fn ask_address(
        &self,
        config: &HostMcpRun,
        host: &str,
        taint_sources: Vec<String>,
        wait: Duration,
    ) -> Result<bool, String> {
        let question = OwnerQuestion {
            kind: "approval".into(),
            action: "machine.network".into(),
            summary: format!("Let this chat's computer reach {host}"),
            details: json!({ "host": host }),
            audience: "owner".into(),
            taint_sources,
            page: String::new(),
            rule: String::new(),
            space_id: String::new(),
            place: String::new(),
        };
        let call_id = crate::host::remote::remote_control::random_id("qaddress_");
        let patience = Patience {
            wait: self.approval_wait_or_sign_in(wait).min(wait),
            later: None,
        };
        report_progress(format!(
            "Waiting for the owner: may this chat's computer reach {host}?"
        ))
        .await;
        match self
            .ask_owner_internal(config, &call_id, &question, patience)
            .await
        {
            InternalApprovalOutcome::AllowedOnce(_) | InternalApprovalOutcome::AllowedRun(_) => {
                Ok(false)
            }
            InternalApprovalOutcome::AllowedAlways(_) => Ok(true),
            InternalApprovalOutcome::Refused(_) => Err("the owner said no".into()),
            InternalApprovalOutcome::TimedOut { .. } => {
                Err("the owner didn't answer in time".into())
            }
            InternalApprovalOutcome::Cancelled => Err("this was stopped".into()),
            InternalApprovalOutcome::Unavailable(why) => {
                Err(format!("the owner couldn't be asked, because {why}"))
            }
        }
    }

    async fn work_at(
        &self,
        config: &HostMcpRun,
        desk: &Desk,
        action: ScreenHostAction,
        args: &Value,
    ) -> Result<DispatchOutput, String> {
        let (computer, root, always) = (&desk.computer, &desk.root, &desk.always);
        let read =
            |act: Value| async move { computer.screen(act).await.map_err(|why| why.message) };
        match action {
            ScreenHostAction::Windows => {
                let said = read(json!({ "kind": "windows" })).await?;
                Ok(DispatchOutput::json(desk.with(|screen| {
                    screen.see_windows(&said);
                    screen.shown_windows(&said)
                })))
            }
            ScreenHostAction::Look => {
                // An app may have saved something since, and the job may have changed a file.
                let _ = computer.pull(root, always).await;
                computer
                    .push(root, always)
                    .await
                    .map_err(|why| why.message)?;
                let act = desk.with(|screen| screen.look(args))?;
                let said = read(act).await?;
                let mut shown = desk.with(|screen| screen.see(&said));
                shown["job_files"] = json!(computer.path_there(root).map_err(|why| why.message)?);
                let mut output = DispatchOutput::json(shown);
                if let (Some(data), Some(kind)) = (
                    said["picture"]["data"].as_str(),
                    said["picture"]["type"].as_str(),
                ) {
                    output.images.push(ImageAttachment {
                        data_base64: data.to_owned(),
                        mime_type: kind.to_owned(),
                    });
                }
                Ok(output)
            }
            _ => {
                let allowed = desk.with(|screen| match action {
                    ScreenHostAction::Click => screen.click(args),
                    ScreenHostAction::Type => screen.type_text(args),
                    ScreenHostAction::Key => screen.key(args),
                    ScreenHostAction::Scroll => screen.scroll(args),
                    ScreenHostAction::Drag => screen.drag(args),
                    ScreenHostAction::Open | ScreenHostAction::Look | ScreenHostAction::Windows => {
                        ScreenMemory::open(args, &desk.hosts)
                    }
                })?;
                if action == ScreenHostAction::Open {
                    computer
                        .push(root, always)
                        .await
                        .map_err(|why| why.message)?;
                }
                let Allowed { act, done } = allowed;
                let sent = change_sent(false);
                let said = computer.screen(act).await;
                // Whatever happened, the numbers belong to the screen before it.
                desk.with(ScreenMemory::forget_controls);
                let mut said = match said {
                    Ok(said) => {
                        sent.answered();
                        said
                    }
                    Err(why) => {
                        if !why.may_have_happened() {
                            sent.answered();
                        }
                        return Err(why.message);
                    }
                };
                if action == ScreenHostAction::Open {
                    desk.with(|screen| screen.opened(&said["window"]));
                }
                if action != ScreenHostAction::Scroll {
                    if let Err(why) = computer.pull(root, always).await {
                        said["files_note"] = json!(format!(
                            "What changed in the job's files couldn't be brought back yet: {why}"
                        ));
                    }
                    self.write_down(config, desk, done);
                }
                Ok(DispatchOutput::json(said))
            }
        }
    }

    /// A Bot's job lists what it did on the screen. A chat's goes into the recording, when one runs.
    fn write_down(&self, config: &HostMcpRun, desk: &Desk, done: String) {
        if matches!(desk.seen_by, SeenBy::Chat(_)) {
            if let Ok(control) = self.control() {
                let done = machines::for_chat(&done);
                machines::note_step(&control, config.session_id.trim(), &done);
            }
            return;
        }
        self.record_fact_public(
            config,
            RecordedFact {
                id: String::new(),
                at: now_iso(),
                kind: "action".into(),
                summary: done,
                exit_code: None,
                passed: Some(true),
                url: None,
                details: None,
                data: None,
            },
        );
    }
}

/// The host of an address that is closed now but could be opened. One that never opens is refused right here.
fn closed_host(address: &str, hosts: &[String]) -> Result<Option<String>, String> {
    let Err(why) = ScreenMemory::open(&json!({ "address": address }), hosts) else {
        return Ok(None);
    };
    let url = url::Url::parse(address).map_err(|_| why.clone())?;
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
        return Err("Start the app and show its port with machine.preview first. Then this computer's browser opens it too.".into());
    }
    let names = matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && misty_core::safety::sites::blocked(&host).is_none();
    if !names {
        return Err(why);
    }
    Ok(Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    }))
}

/// Whose computer it is, with what its agent last saw on the screen.
struct Desk {
    computer: InUse,
    root: std::path::PathBuf,
    always: Vec<String>,
    hosts: Vec<String>,
    seen_by: SeenBy,
}

enum SeenBy {
    Job(Arc<Mutex<ActiveBotJob>>),
    Chat(Arc<machines::Chat>),
}

impl Desk {
    fn with<T>(&self, look: impl FnOnce(&mut ScreenMemory) -> T) -> T {
        match &self.seen_by {
            SeenBy::Job(job) => look(&mut lock(job).screen),
            SeenBy::Chat(chat) => look(&mut chat.screen()),
        }
    }
}

fn lock(job: &Mutex<ActiveBotJob>) -> std::sync::MutexGuard<'_, ActiveBotJob> {
    job.lock().unwrap_or_else(PoisonError::into_inner)
}

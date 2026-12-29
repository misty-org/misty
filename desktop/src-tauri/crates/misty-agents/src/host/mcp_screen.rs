//! A Bot's own computer, as its tools use it: started when a job first needs it, and looked at and worked on through
//! the eight `screen` tools.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::tools::{CallerKind, HostAction, ScreenHostAction};
use serde_json::{json, Value};

use super::{
    now_iso, report_progress, wait_caller_gone, DispatchOutput, HostMcpRun, HostMcpServer,
    ImageAttachment, InternalApprovalOutcome, OwnerQuestion, Patience, PROGRESS_HEARTBEAT,
};
use crate::host::bot_jobs::{ActiveBotJob, RecordedFact};
use crate::host::bot_machine::{BotComputer, BotKey, InUse};
use crate::host::bot_screen::{Allowed, ScreenMemory};
use crate::host::job_copy::command_root;
use crate::host::mcp_call::{change_sent, note_unreachable};
use crate::host::remote_control::kept_files;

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
            let call_id = crate::host::remote_control::random_id("qcomputer_");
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
        let always = kept_files(&root).await?;
        let read = |act: Value| {
            let computer = &computer;
            async move { computer.screen(act).await.map_err(|why| why.message) }
        };
        match action {
            ScreenHostAction::Windows => {
                let said = read(json!({ "kind": "windows" })).await?;
                let mut job = lock(&job);
                job.screen.see_windows(&said);
                Ok(DispatchOutput::json(job.screen.shown_windows(&said)))
            }
            ScreenHostAction::Look => {
                // An app may have saved something since, and the job may have changed a file.
                let _ = computer.pull(&root, &always).await;
                computer
                    .push(&root, &always)
                    .await
                    .map_err(|why| why.message)?;
                let act = lock(&job).screen.look(args)?;
                let said = read(act).await?;
                let mut shown = lock(&job).screen.see(&said);
                shown["job_files"] = json!(computer.path_there(&root).map_err(|why| why.message)?);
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
                let allowed = {
                    let job = lock(&job);
                    match action {
                        ScreenHostAction::Click => job.screen.click(args),
                        ScreenHostAction::Type => job.screen.type_text(args),
                        ScreenHostAction::Key => job.screen.key(args),
                        ScreenHostAction::Scroll => job.screen.scroll(args),
                        ScreenHostAction::Drag => job.screen.drag(args),
                        ScreenHostAction::Open
                        | ScreenHostAction::Look
                        | ScreenHostAction::Windows => {
                            ScreenMemory::open(args, &config.card.allowed_network_hosts)
                        }
                    }
                }?;
                if action == ScreenHostAction::Open {
                    computer
                        .push(&root, &always)
                        .await
                        .map_err(|why| why.message)?;
                }
                let Allowed { act, done } = allowed;
                let sent = change_sent(false);
                let said = computer.screen(act).await;
                // Whatever happened, the numbers belong to the screen before it.
                lock(&job).screen.forget_controls();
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
                    lock(&job).screen.opened(&said["window"]);
                }
                if action != ScreenHostAction::Scroll {
                    if let Err(why) = computer.pull(&root, &always).await {
                        said["files_note"] = json!(format!(
                            "What changed in the job's files couldn't be brought back yet: {why}"
                        ));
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
                Ok(DispatchOutput::json(said))
            }
        }
    }
}

fn lock(job: &Mutex<ActiveBotJob>) -> std::sync::MutexGuard<'_, ActiveBotJob> {
    job.lock().unwrap_or_else(PoisonError::into_inner)
}

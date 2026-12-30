//! What the owner sees and does about a Bot's own computer from the app, and what the day's clean-up erases.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use misty_core::protocol::{HostError, Reply};
use serde_json::{json, Value};

use super::RemoteControl;
use crate::host::bots::bot_jobs::ActiveBotJob;
use crate::host::bots::bot_machine::BotKey;
use crate::host::projects::job_copy::{command_root, JobCopy};

/// A deleted Bot can still be brought back for a moment, so its computer stays for a day.
const KEPT_AFTER_DELETING: i64 = 24 * 60 * 60;

/// The Bots whose computers stay. Nothing when the list can't be read as one, so nothing is erased by mistake.
fn bots_to_keep(answer: &Value, now: i64) -> Option<HashSet<String>> {
    let mut keep = HashSet::new();
    for bot in answer["bots"].as_array()? {
        let id = bot["id"].as_str().filter(|id| !id.is_empty())?;
        let long_gone = bot["archived_at"]
            .as_str()
            .and_then(|at| at.parse::<jiff::Timestamp>().ok())
            .is_some_and(|at| now - at.as_second() > KEPT_AFTER_DELETING);
        if !long_gone {
            keep.insert(id.to_owned());
        }
    }
    Some(keep)
}

/// The ignored files of a job's folder that still go along.
pub(crate) async fn kept_files(root: &Path) -> Result<Vec<String>, String> {
    let copy = JobCopy::of(root);
    if !copy.is_there() {
        return Ok(Vec::new());
    }
    tokio::task::spawn_blocking(move || copy.kept_though_ignored())
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

impl RemoteControl {
    /// Brings back what the apps on a Bot's own computer saved since the job's last look or action there. An app can
    /// still be writing when a key press has long been answered.
    pub(crate) async fn bring_back_files(
        &self,
        bot_id: &str,
        job: &Mutex<ActiveBotJob>,
    ) -> Result<(), String> {
        let folder = {
            let job = job.lock().unwrap_or_else(PoisonError::into_inner);
            // Only a job that used the screen has this, and a command leaves nothing running that could still save.
            if job.door.is_none() {
                return Ok(());
            }
            job.scratch_dir.clone()
        };
        let bot = BotKey {
            account: self.account_id(),
            bot_id: bot_id.to_owned(),
        };
        let Some(computer) = self.machines().if_on(&bot, &[]) else {
            return Ok(());
        };
        let root = command_root(&folder).map_err(|error| error.to_string())?;
        let always = kept_files(&root).await?;
        match computer.pull(&root, &always).await {
            Err(why) if why.code != "gone" => Err(why.message),
            _ => Ok(()),
        }
    }

    async fn verified_bot_network_hosts(&self, bot_id: &str) -> Result<Vec<String>, HostError> {
        match self.fetch_verified_card("", Some(bot_id), None).await {
            Ok(card) => Ok(card.spec.allowed_network_hosts),
            Err(super::queued::Problem::Later(_)) => self
                .card_verifier
                .verified_allowed_network_hosts(bot_id)
                .ok_or_else(|| {
                    HostError::Failed(
                        "Could not verify this Bot's signed card network allowlist while offline."
                            .into(),
                    )
                }),
            Err(super::queued::Problem::Refused(why)) => Err(HostError::Failed(why)),
        }
    }

    /// Answers one question about a Bot's own computer.
    pub(crate) async fn handle_bot_computer(&self, ask: &str) -> Result<Reply, HostError> {
        let failed = |why: String| HostError::Failed(why);
        let asked: Value = serde_json::from_str(ask)
            .map_err(|error| failed(format!("That can't be read: {error}")))?;
        let bot = BotKey {
            account: self.account_id(),
            bot_id: asked["bot"].as_str().unwrap_or_default().to_owned(),
        };
        if bot.account.is_empty() || bot.bot_id.is_empty() {
            return Err(failed("Sign in to use a Bot's own computer.".into()));
        }
        let machines = self.machines();
        let done = |went: Result<(), crate::host::bots::bot_machine::Trouble>| {
            went.map(|()| json!({})).map_err(|why| failed(why.message))
        };
        let answer = match asked["do"].as_str().unwrap_or_default() {
            "state" => machines.state(&bot).await,
            "prepare" => {
                machines.prepare();
                machines.state(&bot).await
            }
            "reset" => done(machines.reset(&bot).await)?,
            "sleep" => machines
                .sleep(&bot)
                .await
                .map_err(|why| failed(why.message))?,
            "wake" => machines
                .wake(&bot)
                .await
                .map_err(|why| failed(why.message))?,
            "setup_get" => machines.setup_get(&bot),
            "setup_save" => machines
                .setup_save(
                    &bot,
                    asked["repo"].as_str().unwrap_or("default"),
                    asked["script"].as_str().unwrap_or_default(),
                    asked["note"].as_str().unwrap_or_default(),
                )
                .map_err(|why| failed(why.message))?,
            "setup_rollback" => machines
                .setup_rollback(
                    &bot,
                    u32::try_from(asked["version"].as_u64().unwrap_or(0)).unwrap_or(0),
                )
                .map_err(|why| failed(why.message))?,
            "setup_run" => {
                let hosts = self.verified_bot_network_hosts(&bot.bot_id).await?;
                machines
                    .setup_run(&bot, &hosts)
                    .await
                    .map_err(|why| failed(why.message))?
            }
            "egress_info" => machines.egress_info(&bot),
            "egress_clear" => done(machines.egress_clear(&bot))?,
            "broker_secrets_set" => {
                let rules: Vec<crate::host::bots::bot_machine::BrokeredSecretRule> =
                    serde_json::from_value(asked["rules"].clone())
                        .map_err(|err| failed(format!("Invalid secret broker rules: {err}")))?;
                let hosts = if rules.is_empty() {
                    Vec::new()
                } else {
                    self.verified_bot_network_hosts(&bot.bot_id).await?
                };
                machines
                    .broker_secrets_set(&bot, rules, &hosts)
                    .map_err(|why| failed(why.message))?
            }
            "frame" => match machines.frame(&bot).await {
                Ok(frame) => frame,
                // Nothing to see is an answer: the panel asks every second.
                Err(why) if why.code == "gone" => json!({ "picture": null }),
                Err(why) => return Err(failed(why.message)),
            },
            "take_over" => done(machines.take_over(&bot, asked["taken"] == json!(true)))?,
            "input" => done(machines.owner_does(&bot, asked["input"].clone()).await)?,
            other => return Err(failed(format!("There is no `{other}` here."))),
        };
        Ok(Reply::Json(answer.to_string()))
    }

    /// Erases the computers of Bots that were deleted.
    pub(super) async fn forget_deleted_computers(&self) {
        let account = self.account_id();
        if account.is_empty() {
            return;
        }
        let Ok(answer) = self.realtime.get("/me/bots").await else {
            return;
        };
        let now = jiff::Timestamp::now().as_second();
        // Somebody else may have signed in while the list was on its way.
        if let Some(keep) = bots_to_keep(&answer, now).filter(|_| account == self.account_id()) {
            self.machines().forget_missing(&account, &keep).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_is_erased_only_a_day_after_its_bot_was_deleted() {
        let now = "2026-12-28T12:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second();
        let bots = json!({ "bots": [
            { "id": "here" },
            { "id": "just_deleted", "archived_at": "2026-12-28T11:00:00Z" },
            { "id": "deleted", "archived_at": "2026-12-20T11:00:00Z" },
            { "id": "odd", "archived_at": "yesterday" },
        ] });
        let keep = bots_to_keep(&bots, now).unwrap();
        assert!(["here", "just_deleted", "odd"]
            .iter()
            .all(|id| keep.contains(*id)));
        assert!(!keep.contains("deleted"));
    }

    #[test]
    fn a_list_that_cannot_be_read_erases_nothing() {
        for wrong in [json!({}), json!({ "bots": null }), json!({ "bots": [{}] })] {
            assert!(bots_to_keep(&wrong, 0).is_none(), "{wrong}");
        }
    }
}

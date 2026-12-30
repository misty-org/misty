//! At the end of a job, the Bot's own CLI is asked whether the answer fits what Misty recorded. The call has no tools:
//! it gets text and answers with text. When it can't be made, the report says so.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::engine::bot_lockdown::BotLockdownConfig;
use crate::engine::EngineKind;

use super::{lock, RemoteControl};
use crate::host::bots::bot_card::VerifiedBotCard;
use crate::host::bots::bot_jobs::ActiveBotJob;
use crate::host::bots::bot_proof::{doubts_in, Doubt, CHECK_RULES};

/// How often a job is looked at that may have been stopped meanwhile.
const STILL_THERE: Duration = Duration::from_millis(500);

impl RemoteControl {
    /// Compares what a Bot says it did with the facts of its job.
    pub(super) async fn check_job_proof(
        self: &Arc<Self>,
        card: &VerifiedBotCard,
        job: &Arc<Mutex<ActiveBotJob>>,
        asked: &[String],
        answer: &str,
    ) {
        let (job_id, text) = {
            let job = lock(job);
            if !job.needs_check(answer) {
                return;
            }
            (job.job_id.clone(), job.check_text(asked, answer))
        };
        // It runs by itself, so that it puts its folder away also when the job was stopped.
        let (this, card) = (self.clone(), card.clone());
        let asking = self
            .runtime
            .spawn(async move { this.ask_for_doubts(&card, text).await });
        let stopped = async {
            while self.active_jobs.get(&job_id).is_some() {
                tokio::time::sleep(STILL_THERE).await;
            }
        };
        let found = tokio::select! {
            found = asking => found.unwrap_or_else(|error| Err(error.to_string())),
            () = stopped => return,
        };
        let mut job = lock(job);
        match found {
            Ok(doubts) => job.take_doubts(doubts),
            Err(why) => {
                tracing::warn!(%job_id, %why, "a Bot's answer couldn't be checked against its facts");
                job.check_failed(answer);
            }
        }
    }

    async fn ask_for_doubts(
        &self,
        card: &VerifiedBotCard,
        text: String,
    ) -> Result<Vec<Doubt>, String> {
        let engine = EngineKind::from_id(&card.provider)
            .filter(|kind| BotLockdownConfig::supports(*kind))
            .ok_or("its agent has tools of its own that Misty can't switch off")?;
        self.local_db.check_daily_cap(
            &card.bot_id,
            &card.provider,
            card.daily_minutes_limit,
            card.daily_usd_limit_cents,
            None,
        )?;
        let model = card.model.as_deref().unwrap_or_default();
        let (answer, _) = self.ask_quietly(engine, model, CHECK_RULES, text).await?;
        doubts_in(&answer).ok_or_else(|| "its answer couldn't be read".to_owned())
    }
}

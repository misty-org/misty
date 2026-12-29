//! The workflows of the Automations page, run by the background program. The `workflows` crate has them; this gives it
//! the person's agents, the sealed store for its secrets and a way to tell the open windows.

use std::sync::{Arc, OnceLock, Weak};

use crate::engine::bot_lockdown::BotLockdownConfig;
use crate::engine::EngineKind;
use misty_core::protocol::{AuthState, HostError, HostEvent, Reply};
use serde_json::{json, Value};
use crate::workflows::{Asked, Outside, Workflows};

use super::{computer_name, RemoteControl};

/// Where the secrets and accounts of workflows are sealed.
const SECRETS: &str = "misty.workflows";

#[derive(Default)]
pub(crate) struct Hosted(OnceLock<Workflows>);

struct Computer(Weak<RemoteControl>);

impl Computer {
    fn control(&self) -> Result<Arc<RemoteControl>, String> {
        self.0.upgrade().ok_or_else(|| "Misty is closing.".into())
    }
}

/// The signed-in agents that answer without tools or files of their own.
fn ready(control: &RemoteControl) -> Vec<EngineKind> {
    let agents = control.providers.probe(&computer_name(), false);
    EngineKind::ALL
        .into_iter()
        .filter(|kind| {
            BotLockdownConfig::supports(*kind)
                && agents.iter().any(|agent| {
                    agent.id == kind.id()
                        && agent.installed
                        && !matches!(agent.auth_state, AuthState::SignedOut | AuthState::Expired)
                })
        })
        .collect()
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

    fn next_time(&self, cron: &str, timezone: &str, after: i64) -> Result<Option<i64>, String> {
        crate::host::cron::check(cron, timezone)?;
        let after = u64::try_from(after).unwrap_or(0);
        Ok(crate::host::cron::next_time(cron, timezone, after).and_then(|next| next.try_into().ok()))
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
            let event = event.to_string();
            control.clients.tell_apps(&HostEvent::Workflows { event });
        }
    }
}

impl RemoteControl {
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
        let workflows =
            workflows.ok_or_else(|| HostError::Failed("The workflows couldn't be opened.".into()))?;
        let answer = workflows.handle(asked).await.map_err(HostError::Failed)?;
        Ok(Reply::Json(answer.to_string()))
    }
}

//! One way for every run to begin, to end and to be stopped, whoever started it: a chat, a Bot, a script, or a turn that
//! goes on by itself. The server decides which family a run belongs to, how deep it is and which Spaces it may reach.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

use crate::host::mcp::permits::Permit;
use crate::host::remote::realtime::Failure;
use crate::host::remote::remote_control::{lock, RemoteControl};
use crate::permits::{Given, Kind, Mode, Only, StartedBy};

/// Stands for "none" in a list of allowed Spaces, where an empty list is every Space. No Space has this ID.
pub(crate) const NO_SPACE: &str = "none";

/// How often the passes of running agents are renewed. They last an hour.
const RENEW_EVERY: std::time::Duration = std::time::Duration::from_secs(20 * 60);

pub(crate) type NoRun = (&'static str, String);

#[derive(Debug, Clone)]
pub(crate) struct NewRun {
    pub id: String,
    pub session_id: String,
    pub title: String,
    /// What it asks for. The server holds it to what its person, the run above it and its Bot's card allow.
    pub given: Given,
    pub parent_run_id: String,
    /// The earlier run whose job this one goes on with.
    pub continues_run_id: String,
    /// Its family and depth as this computer knows them. The server's word counts when it can be asked.
    pub family_id: String,
    pub depth: u32,
    pub bot: Option<NewBotRun>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct NewBotRun {
    pub bot_id: String,
    pub card_version: i64,
    /// What another Bot asked for, when the job came from there.
    pub exchange_id: String,
    pub origin_kind: String,
}

/// What the server gave a run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RunGrant {
    /// Empty when there is no connection. The run then has no tools that need the server.
    pub pass: String,
    pub family_id: String,
    pub parent_run_id: String,
    pub depth: u32,
    pub spaces: Vec<String>,
    /// What the run may do. None without a connection, and from a server that gives none yet.
    pub permit: Option<Arc<Permit>>,
}

/// How long a Bot waits for a server that may be out of reach before it works without it.
const OFFLINE_WAIT: std::time::Duration = std::time::Duration::from_secs(8);
/// The same for a chat, where a person is watching.
const OFFLINE_CHAT_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

/// The Spaces both may reach. An empty list is every Space.
pub(crate) fn narrow_spaces(parent: &[String], child: &[String]) -> Vec<String> {
    if parent.is_empty() {
        return child.to_vec();
    }
    if child.is_empty() {
        return parent.to_vec();
    }
    let shared: Vec<String> = child
        .iter()
        .filter(|id| parent.contains(id))
        .cloned()
        .collect();
    if shared.is_empty() {
        return vec![NO_SPACE.to_owned()];
    }
    shared
}

pub(crate) fn asked_spaces(spaces: &[String]) -> Value {
    if spaces.is_empty() {
        return Value::Null;
    }
    json!(spaces
        .iter()
        .filter(|id| *id != NO_SPACE)
        .collect::<Vec<_>>())
}

/// What an agent in `mode` and `spaces` is started with. Its folder, and the folders, websites, hosts and servers on a
/// Bot's card, are looked after on this computer, so the server isn't told of them.
pub(crate) fn given_to(mode: Mode, spaces: &[String], started_by: StartedBy) -> Given {
    let mut given = Given::open(mode);
    if !spaces.is_empty() {
        let these = spaces
            .iter()
            .filter(|id| *id != NO_SPACE)
            .cloned()
            .collect();
        given.reach.insert(Kind::Space, Only { any: false, these });
    }
    given.started_by = started_by;
    given
}

/// The Spaces a run is given, as a card lists them: an empty list is every Space.
pub(crate) fn listed_spaces(given: &Given) -> Vec<String> {
    match given.reach.get(&Kind::Space) {
        Some(spaces) if spaces.any => Vec::new(),
        Some(spaces) if !spaces.these.is_empty() => spaces.these.clone(),
        _ => vec![NO_SPACE.to_owned()],
    }
}

fn why_not(error: &Failure) -> NoRun {
    let said = |code, words: &str| (code, words.to_owned());
    match error.code() {
        "run_stopped" => said("stopped", "This job was stopped."),
        "too_deep" | "delegation_depth_exceeded" => said(
            "too_deep",
            "Agents can only start other agents two levels deep.",
        ),
        "limit_reached" => said(
            "limit_reached",
            "This job has used up its limit. Send a message to start again.",
        ),
        "daily_limit_exceeded" => said("daily_limit", "This Bot has used up its limit for today."),
        "bot_busy" => said(
            "bot_busy",
            "This Bot is still working on something else in this conversation.",
        ),
        "bot_disabled" => said("refused", "This Bot is switched off."),
        "exchange_not_open" | "job_not_active" => said("refused", "This job isn't open anymore."),
        _ if error.is_final() => (
            "refused",
            format!("Misty's server refused this run ({error})."),
        ),
        _ => (
            "unavailable",
            format!("Misty's server can't be reached right now ({error})."),
        ),
    }
}

pub(crate) fn encoded(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.trim().as_bytes()).collect()
}

impl NewRun {
    pub(super) fn family(&self) -> String {
        [
            &self.family_id,
            &self.continues_run_id,
            &self.parent_run_id,
            &self.id,
        ]
        .into_iter()
        .find(|id| !id.trim().is_empty())
        .cloned()
        .unwrap_or_default()
    }

    /// What it has without the server. Both Bots and ordinary chats keep working offline for local and personal tools
    /// (with no run pass, so every Space call still fails closed). They keep the Spaces they are limited to, since an
    /// empty list is every Space. What the server does answer counts either way.
    pub(super) fn without_server(&self) -> RunGrant {
        RunGrant {
            family_id: self.family(),
            parent_run_id: self.parent_run_id.clone(),
            depth: self.depth,
            spaces: listed_spaces(&self.given),
            ..RunGrant::default()
        }
    }
}

impl RemoteControl {
    /// Registers a run and gets its pass. Refused when its family was stopped, is used up or is too deep.
    pub(crate) async fn begin_run(&self, run: NewRun) -> Result<RunGrant, NoRun> {
        let family = run.family();
        if self.wakes.is_family_stopped(&family) {
            return Err(("stopped", "This job was stopped.".into()));
        }
        let without_server = run.without_server();
        let status = self.realtime.status();
        if !status.signed_in {
            return Ok(without_server);
        }
        if !self.lost_runs_ended.load(Ordering::SeqCst) {
            lock(&self.begun_runs).insert(run.id.clone());
        }
        let is_bot = run.bot.is_some();
        let asked = self.ask_for_run(run, family);
        let wait = if !status.connected && !is_bot {
            OFFLINE_CHAT_WAIT
        } else if !status.connected {
            OFFLINE_WAIT
        } else {
            std::time::Duration::from_secs(12)
        };
        match tokio::time::timeout(wait, asked).await {
            Err(_) | Ok(Err(("unavailable", _))) => Ok(without_server),
            Ok(answered) => answered,
        }
    }

    async fn ask_for_run(&self, run: NewRun, family: String) -> Result<RunGrant, NoRun> {
        let title: String = run.title.chars().take(120).collect();
        let mut body = json!({
            "id": run.id,
            "kind": "agent",
            "session_id": run.session_id,
            "title": title,
            "given": run.given,
        });
        for (name, value) in [
            ("parent_run_id", &run.parent_run_id),
            ("continues_run_id", &run.continues_run_id),
        ] {
            if !value.trim().is_empty() {
                body[name] = json!(value);
            }
        }
        if let Some(bot) = &run.bot {
            let mut job = json!({
                "id": run.id,
                "session_id": run.session_id,
                "device_id": self.own_device_id(),
                "state": "running",
                "card_version": bot.card_version.max(1),
                "title": title,
            });
            if !run.parent_run_id.trim().is_empty() {
                job["parent_job_id"] = json!(run.parent_run_id);
            }
            if matches!(
                bot.origin_kind.as_str(),
                "user" | "automation" | "bot" | "mention"
            ) {
                job["origin_kind"] = json!(bot.origin_kind);
            }
            let made = self
                .realtime
                .call(&format!("/me/bots/{}/jobs", encoded(&bot.bot_id)), job)
                .await;
            if let Err(error) = made {
                // The same job again, after a start that didn't work out. Whether it may still run is the run's question.
                if error.status() != Some(409) || !matches!(error.code(), "" | "conflict") {
                    return Err(why_not(&error));
                }
            }
            body["kind"] = json!("bot");
            body["bot_id"] = json!(bot.bot_id);
            body["job_id"] = json!(run.id);
            if !bot.exchange_id.trim().is_empty() {
                body["exchange_id"] = json!(bot.exchange_id);
            }
        }
        let asked_at = self.permits.changes_so_far();
        let answer = self
            .realtime
            .call("/me/runs", body)
            .await
            .map_err(|error| why_not(&error))?;
        let pass = answer["pass"]["token"].as_str().unwrap_or("").trim();
        if !pass.starts_with("mrp_") {
            return Err((
                "refused",
                "Misty's server did not give this run a pass.".into(),
            ));
        }
        let begun = &answer["run"];
        let said = |name: &str| {
            begun[name]
                .as_str()
                .map(str::trim)
                .filter(|id| !id.is_empty())
        };
        let permit = self
            .permits
            .read(&self.device_trust, &answer["permit"], asked_at);
        let asked = listed_spaces(&run.given);
        Ok(RunGrant {
            pass: pass.to_owned(),
            family_id: said("root_run_id").map_or(family, str::to_owned),
            parent_run_id: said("parent_run_id").map_or(run.parent_run_id, str::to_owned),
            depth: begun["depth"].as_u64().unwrap_or(0) as u32,
            spaces: permit.as_ref().map_or_else(
                || asked.clone(),
                |permit| narrow_spaces(&listed_spaces(&permit.given), &asked),
            ),
            permit: permit.map(Arc::new),
        })
    }

    /// Says on the server how a run ended.
    pub(crate) async fn end_run_on_server(&self, run_id: &str, state: &str, used: (i64, i64)) {
        self.late_runs.answered(run_id).await;
        let ended = self
            .realtime
            .patch(
                &format!("/me/runs/{}", encoded(run_id)),
                json!({ "state": state, "seconds_used": used.0.max(0), "cents_used": used.1.max(0) }),
            )
            .await;
        if let Err(error) = ended {
            tracing::debug!(%run_id, %error, "a run's end did not reach the server");
        }
    }

    /// Stops a run on the server, and so on every computer. Without a connection it is kept and sent later.
    pub(crate) async fn stop_run_on_server(&self, run_id: &str, only_branch: bool) {
        self.late_runs.answered(run_id).await;
        let stopped = self
            .realtime
            .call(
                &format!("/me/runs/{}/stop", encoded(run_id)),
                json!({ "only_branch": only_branch }),
            )
            .await;
        let kept = match stopped {
            Err(error) if !error.is_final() => {
                tracing::debug!(%run_id, %error, "a run's stop has to wait for the server");
                self.wakes.save_unsent_stop(run_id, only_branch)
            }
            _ => self.wakes.forget_unsent_stop(run_id),
        };
        if let Err(why) = kept {
            tracing::warn!(%run_id, %why, "a run's stop couldn't be written down");
        }
    }

    pub(crate) async fn send_kept_stops(&self) {
        for (run_id, only_branch) in self.wakes.unsent_stops().unwrap_or_default() {
            self.stop_run_on_server(&run_id, only_branch).await;
        }
    }

    pub(crate) async fn renew_run_pass(self: &Arc<Self>, run_id: &str) -> Option<String> {
        // The live connection can be down for a moment while the server still answers.
        if run_id.trim().is_empty() {
            return None;
        }
        let renewed = self
            .realtime
            .call(&format!("/me/runs/{}/pass", encoded(run_id)), json!({}))
            .await;
        match renewed {
            Ok(answer) => answer["pass"]["token"]
                .as_str()
                .filter(|pass| pass.starts_with("mrp_"))
                .map(str::to_owned),
            Err(error) => {
                if error.code() == "run_stopped" {
                    self.run_was_stopped(run_id).await;
                }
                None
            }
        }
    }

    /// Keeps the passes of long runs from running out, also when they don't use a tool for an hour.
    pub(crate) fn keep_run_passes(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            let mut every = tokio::time::interval(RENEW_EVERY);
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            every.tick().await;
            loop {
                every.tick().await;
                let Some(this) = weak.upgrade() else { break };
                this.renew_all_passes().await;
            }
        });
    }

    pub(crate) async fn renew_all_passes(self: &Arc<Self>) {
        self.renew_passes(|_| true).await;
    }

    /// Renews the pass of one run. Answers whether the server lets it go on.
    pub(crate) async fn renew_passes_of(self: &Arc<Self>, run_id: &str) -> bool {
        self.renew_passes(|run| run == run_id).await
    }

    async fn renew_passes(self: &Arc<Self>, of: impl Fn(&str) -> bool) -> bool {
        let mut renewed = false;
        for run in self.mcp_server.active_runs() {
            if !run.run_pass_token.starts_with("mrp_") || !of(&run.job_id) {
                continue;
            }
            if let Some(pass) = self.renew_run_pass(&run.job_id).await {
                self.mcp_server.update_run_pass(&run, pass);
                renewed = true;
            }
        }
        renewed
    }

    /// Ends the runs that were going on when this program last ended. Until then their Bots would count as busy.
    pub(crate) async fn end_lost_runs(&self) {
        if self.lost_runs_ended.load(Ordering::SeqCst) {
            return;
        }
        let device = self.own_device_id();
        let Ok(active) = self.realtime.get("/me/runs?active=1").await else {
            return;
        };
        let Ok(unfinished) = self.wakes.unfinished_batches() else {
            return;
        };
        if device.is_empty() {
            return;
        }
        for run in active["runs"].as_array().into_iter().flatten() {
            let id = run["id"].as_str().unwrap_or_default();
            let ours = run["device_id"] == device.as_str() && !id.is_empty();
            if !ours
                || unfinished.contains(id)
                || lock(&self.begun_runs).contains(id)
                // It waits in the queue and runs under the same name.
                || self.has_ticket(id) == Some(false)
                || self.concerns_here(id)
            {
                continue;
            }
            tracing::info!(run_id = %id, "ending a run that this program left behind");
            match run["bot_id"].as_str().filter(|bot| !bot.is_empty()) {
                Some(bot_id) => {
                    self.end_failed_start(bot_id, id, "Misty was closed or restarted.")
                        .await;
                    self.answer_for_lost_job(bot_id, id).await;
                }
                None => self.end_run_on_server(id, "failed", (0, 0)).await,
            }
        }
        self.lost_runs_ended.store(true, Ordering::SeqCst);
        lock(&self.begun_runs).clear();
    }

    /// Everything on this computer that belongs to a run: itself and what it started, directly or not.
    fn branch_here(&self, run_id: &str) -> Vec<String> {
        let started: Vec<(String, String)> = self
            .mcp_server
            .active_runs()
            .into_iter()
            .map(|run| (run.job_id, run.parent_job_id))
            .chain(
                self.open_bot_agents()
                    .into_iter()
                    .map(|agent| (agent.id, agent.parent)),
            )
            .collect();
        let mut branch = vec![run_id.to_owned()];
        let mut at = 0;
        while let Some(parent) = branch.get(at).cloned() {
            for (run, started_by) in &started {
                if *started_by == parent && !branch.contains(run) {
                    branch.push(run.clone());
                }
            }
            at += 1;
        }
        branch
    }

    fn family_here(&self, family_id: &str) -> Vec<String> {
        self.mcp_server
            .active_runs()
            .into_iter()
            .filter(|run| run.family() == family_id)
            .map(|run| run.job_id)
            .chain(
                self.open_bot_agents()
                    .into_iter()
                    .filter(|agent| agent.work.own_family == family_id)
                    .map(|agent| agent.id),
            )
            .collect()
    }

    /// Ends one run on this computer at once: its tools first, so nothing it still tries goes through.
    pub(crate) async fn halt_run(self: &Arc<Self>, run_id: &str) {
        // Stopping a Bot's agent takes a while. A chat's end still needs to know what it had read.
        if self.active_jobs.get(run_id).is_some() {
            self.mcp_server.unregister_by_job_id(run_id);
        }
        let has_ticket = self.stop_ticket_of_run(run_id).await;
        self.mcp_server.unregister_by_job_id(run_id);
        let tracked = self.agent_runs.remove(run_id);
        let by = self.owner_actor_id("run-stopped");
        let bots_session = self
            .active_jobs
            .get(run_id)
            .map(|job| lock(&job).session_id.clone());
        let own_session = tracked
            .as_ref()
            .filter(|_| !has_ticket)
            .map(|run| run.session_id.clone());
        for session in [bots_session, own_session].into_iter().flatten() {
            if let Ok(stopping) = self.engines.stop(&session, by.clone(), false) {
                let _ = stopping.await;
            }
        }
        if let Some(run) = &tracked {
            self.tell_chat_agents(&run.parent_session);
        }
    }

    /// Stops a whole family on this computer: its runs, the agents they started, what waits to wake them, their open
    /// questions and what they asked other Bots for.
    pub(crate) async fn stop_run_family(self: &Arc<Self>, family_id: &str, reason: &str) {
        let family_id = family_id.trim();
        if family_id.is_empty() {
            return;
        }
        // Written down first, so it holds even when Misty is closed right now.
        let stopped = self
            .wakes
            .stop_family(family_id, reason)
            .unwrap_or_default();
        for run_id in self.family_here(family_id) {
            self.halt_run(&run_id).await;
        }
        self.halt_run(family_id).await;
        let mut canceled: HashSet<String> = stopped
            .canceled_links
            .into_iter()
            .map(|link| link.exchange_id)
            .collect();
        canceled.extend(
            self.exchanges
                .cancel_children_of(family_id)
                .into_iter()
                .map(|child| child.exchange_id),
        );
        self.cancel_exchanges(canceled).await;
    }

    pub(crate) async fn cancel_exchanges(&self, exchange_ids: impl IntoIterator<Item = String>) {
        if !self.realtime.status().signed_in {
            return;
        }
        for exchange_id in exchange_ids {
            let told = self
                .realtime
                .patch(
                    &format!("/me/bots/exchanges/{}", encoded(&exchange_id)),
                    json!({ "state": "canceled" }),
                )
                .await;
            if let Err(error) = told {
                tracing::debug!(%exchange_id, %error, "an exchange's cancel did not reach the server");
            }
        }
    }

    /// Stops one run and what it started. The runs above and beside it go on.
    pub(crate) async fn stop_run_branch(self: &Arc<Self>, run_id: &str, reason: &str) {
        for id in self.branch_here(run_id) {
            let _ = self.wakes.stop_family(&id, reason);
            self.halt_run(&id).await;
        }
    }

    /// The owner stopped a Bot's job here. A job another Bot asked for stops alone, and that Bot goes on.
    pub(crate) async fn stop_job(self: &Arc<Self>, job_id: &str, reason: &str) {
        let Some(run) = self
            .mcp_server
            .active_runs()
            .into_iter()
            .find(|run| run.job_id == job_id)
        else {
            return;
        };
        let alone = run.family() != job_id && !run.parent_job_id.trim().is_empty();
        if alone {
            self.stop_run_branch(job_id, reason).await;
        } else {
            self.stop_run_family(run.family(), reason).await;
        }
        self.stop_run_on_server(job_id, alone).await;
    }

    /// The owner stopped a run somewhere else, or its pass was refused for that.
    pub(crate) async fn run_was_stopped(self: &Arc<Self>, run_id: &str) {
        let root = self
            .realtime
            .get(&format!("/me/runs/{}", encoded(run_id)))
            .await
            .ok()
            .filter(|run| run["stopped"] == true)
            .and_then(|run| run["root_run_id"].as_str().map(str::to_owned));
        match root {
            Some(root) if root == run_id => self.stop_run_family(run_id, "stopped_elsewhere").await,
            _ => self.stop_run_branch(run_id, "stopped_elsewhere").await,
        }
    }

    /// Whether anything of this run is on this computer: working, or waiting to go on.
    fn concerns_here(&self, run_id: &str) -> bool {
        self.agent_runs.get(run_id).is_some()
            || self.active_jobs.get(run_id).is_some()
            || self
                .open_bot_agents()
                .iter()
                .any(|agent| agent.id == run_id || agent.parent == run_id)
            || self
                .mcp_server
                .active_runs()
                .iter()
                .any(|run| run.job_id == run_id || run.family() == run_id)
            || self.wakes.waiting_families().contains(run_id)
    }

    /// Follows a run's change on the server. Only a stop matters here: a run that just ended leaves what it started going.
    pub(crate) async fn heard_run_changed(self: &Arc<Self>, run_id: &str) {
        let run_id = run_id.trim();
        if run_id.is_empty() || !self.concerns_here(run_id) {
            return;
        }
        let Ok(run) = self
            .realtime
            .get(&format!("/me/runs/{}", encoded(run_id)))
            .await
        else {
            return;
        };
        if run["stopped"] != true {
            return;
        }
        if run["root_run_id"] == run_id {
            self.stop_run_family(run_id, "stopped_elsewhere").await;
        } else {
            self.stop_run_branch(run_id, "stopped_elsewhere").await;
        }
    }

    /// Looks for stops this computer missed while it was asleep or offline.
    pub(crate) async fn look_for_missed_stops(self: &Arc<Self>) {
        let mut known: HashSet<String> = self
            .mcp_server
            .active_runs()
            .into_iter()
            .filter(|run| run.run_pass_token.starts_with("mrp_"))
            .flat_map(|run| [run.family().to_owned(), run.job_id])
            .collect();
        known.extend(self.open_bot_agents().into_iter().map(|agent| agent.id));
        known.extend(self.wakes.waiting_families());
        if known.is_empty() {
            return;
        }
        let Ok(active) = self.realtime.get("/me/runs?active=1").await else {
            return;
        };
        for run in active["runs"].as_array().into_iter().flatten() {
            if let Some(id) = run["id"].as_str() {
                known.remove(id);
            }
        }
        for run_id in known {
            self.heard_run_changed(&run_id).await;
        }
    }
}

/// Lets one look run at a time, and once more when something changed during it.
#[derive(Default)]
pub(crate) struct OneAtATime {
    running: AtomicBool,
    again: AtomicBool,
}

impl OneAtATime {
    /// Runs `look` until nobody asked for another one. Returns at once when it is already running.
    pub(crate) async fn run<F, Fut>(&self, look: F)
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        self.again.store(true, Ordering::SeqCst);
        while self.again.load(Ordering::SeqCst) {
            if self.running.swap(true, Ordering::SeqCst) {
                return;
            }
            let _free = Free(&self.running);
            while self.again.swap(false, Ordering::SeqCst) {
                look().await;
            }
        }
    }
}

struct Free<'a>(&'a AtomicBool);

impl Drop for Free<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn a_run_never_reaches_more_spaces_than_the_one_that_started_it() {
        assert_eq!(narrow_spaces(&[], &ids(&["sp_1"])), ids(&["sp_1"]));
        assert_eq!(narrow_spaces(&ids(&["sp_1"]), &[]), ids(&["sp_1"]));
        assert_eq!(
            narrow_spaces(&ids(&["sp_1", "sp_2"]), &ids(&["sp_2", "sp_3"])),
            ids(&["sp_2"])
        );
        // No Space in common is none at all. An empty list would have been every Space.
        assert_eq!(
            narrow_spaces(&ids(&["sp_1"]), &ids(&["sp_9"])),
            ids(&[NO_SPACE])
        );
        assert_eq!(
            narrow_spaces(&ids(&[NO_SPACE]), &ids(&["sp_1"])),
            ids(&[NO_SPACE])
        );
        assert_eq!(narrow_spaces(&ids(&[NO_SPACE]), &[]), ids(&[NO_SPACE]));
    }

    #[test]
    fn every_space_and_no_space_are_told_apart_on_the_way_to_the_server_and_back() {
        assert_eq!(asked_spaces(&[]), Value::Null);
        assert_eq!(asked_spaces(&ids(&[NO_SPACE])), json!([]));
        assert_eq!(asked_spaces(&ids(&["sp_1"])), json!(["sp_1"]));
        for spaces in [ids(&[]), ids(&[NO_SPACE]), ids(&["sp_1", "sp_2"])] {
            let given = given_to(Mode::Full, &spaces, StartedBy::Person);
            assert_eq!(listed_spaces(&given), spaces);
        }
        let mut unsaid = Given::open(Mode::Full);
        unsaid.reach.clear();
        assert_eq!(listed_spaces(&unsaid), ids(&[NO_SPACE]));
    }

    #[tokio::test]
    async fn looks_that_overlap_run_once_more_instead_of_side_by_side() {
        let one = Arc::new(OneAtATime::default());
        let (runs, most) = (Arc::new(Lock::default()), Arc::new(Lock::default()));
        type Lock = std::sync::atomic::AtomicUsize;
        let now = Arc::new(Lock::default());
        let look = || {
            let (runs, most, now) = (runs.clone(), most.clone(), now.clone());
            async move {
                runs.fetch_add(1, Ordering::SeqCst);
                most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                now.fetch_sub(1, Ordering::SeqCst);
            }
        };
        futures_util::future::join_all((0..50).map(|_| one.run(look))).await;
        assert_eq!(most.load(Ordering::SeqCst), 1);
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }
}

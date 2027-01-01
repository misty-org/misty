//! Bot and remote turn lifecycle extracted from `remote_control.rs`:
//! - Per-job isolated scratch folder `bots/<bot_id>/<job_id>` (removes `"first open folder"` fallback!).
//! - Memory start index strictly as marked reference data (never concatenated onto `instructions`!).
//! - Real MCP server config + per-run token on every Bot turn (fixes `mcp: Value::Null`!).
//! - CLI built-in tool lockdown via `crate::engine::bot_lockdown::BotLockdownConfig`.
//! - Busy Bot returns `outcome: "waiting"` without dropping messages.
//! - Honest same-owner Stop with escalation to process-group `force_stop` and real confirmation state.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::engine::bot_lockdown::{apply_to_hosted_spec, BotLockdownConfig};
use crate::engine::history_seed::{build_history_seed, SavedTurn, DEFAULT_HISTORY_SEED_CHARS};
use crate::tools::{
    BotCardScope, CallerKind, Page, PermissionMode, ReadSource, RuleValue, TaintState,
};
use misty_core::protocol::agent_runs::AppAsk;
use misty_core::protocol::Reply;
use serde_json::{json, Value};

use super::bot_chat::chat_seed;
use super::{
    lock, normalize_and_cap_approval_policy, now_ms, random_id, shown_file, BotTurnExtra,
    RemoteControl, RemoteTurnStartParams, RemoteTurnStartResult, RequestLedgerEntry,
    MAX_LEDGER_ENTRIES,
};
use crate::host::bots::bot_card::CardError;
use crate::host::bots::bot_jobs::{
    build_fresh_job_seed, create_job_scratch_dir, sweep_expired_scratch_dirs, today_day_key,
    ActiveBotJob, JobStepDecision, SCRATCH_RETENTION,
};
use crate::host::bots::bot_proof::{with_doubts, NotProven, MOST_REMINDERS, PROOF_RULES};
use crate::host::bots::job_lease::Lease;
use crate::host::mcp::mcp_proxy::USUAL_PORT;
use crate::host::mcp::mcp_server::{HostMcpRun, HostMcpServer};
use crate::host::memory::memory_brief::MemoryBrief;
use crate::host::runs::run_family::{encoded, NewBotRun, NewRun, RunGrant};
use crate::host::runs::wakes::{BotAnswer, BotWakeContext, WakeSources};

const MEMORY_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
const SEED_FETCH_WAIT: std::time::Duration = std::time::Duration::from_secs(4);
const MAX_MULTI_TURN_ITERATIONS: usize = 32;

/// H5: Seeds ONLY minimal CLI auth credentials (`~/.codex/auth.json` for Codex,
/// `~/.claude/.credentials.json` for Claude) into `isolated_config_dir` with `0600`
/// permissions — NEVER copying `settings.json`, hooks, skills, or personal MCP configs.
pub(crate) fn seed_isolated_cli_auth(isolated_config_dir: &Path, provider: &str) {
    let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
    else {
        let _ = create_private_dir(isolated_config_dir);
        return;
    };
    seed_isolated_cli_auth_from_home(isolated_config_dir, provider, &home);
}

pub(super) fn seed_isolated_cli_auth_from_home(
    isolated_config_dir: &Path,
    provider: &str,
    home: &Path,
) {
    if let Err(err) = create_private_dir(isolated_config_dir) {
        tracing::warn!(error = %err, "failed to create isolated .cli_config directory");
        return;
    }
    let candidate = match provider.trim().to_ascii_lowercase().as_str() {
        "codex" => Some((
            home.join(".codex").join("auth.json"),
            isolated_config_dir.join("auth.json"),
        )),
        "claude" => Some((
            home.join(".claude").join(".credentials.json"),
            isolated_config_dir.join(".credentials.json"),
        )),
        _ => None,
    };
    let Some((src, dst)) = candidate else {
        return;
    };
    let Ok(meta) = std::fs::symlink_metadata(&src) else {
        return;
    };
    if !meta.file_type().is_file() {
        return;
    }
    let Ok(bytes) = std::fs::read(&src) else {
        return;
    };
    if let Err(err) = write_private_file(&dst, &bytes) {
        tracing::warn!(
            provider = %provider,
            error = %err,
            "failed to seed isolated CLI auth credentials"
        );
    }
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)?;
        f.flush()?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)?;
        f.write_all(bytes)?;
        f.flush()?;
        Ok(())
    }
}

/// How many answers are remembered, to tell the second of two devices that it came too late.
const MOST_ANSWERED: usize = 1_000;

pub(crate) fn parse_saved_turns(session_id: &str, raw: &Value) -> Vec<SavedTurn> {
    let mut out = Vec::new();
    let Some(arr) = raw["turns"].as_array() else {
        return out;
    };
    for item in arr {
        let id = item["id"].as_str().unwrap_or("").to_owned();
        if id.is_empty() {
            continue;
        }
        let doc = &item["document"];
        let prompt = doc["run"]["prompt"]
            .as_str()
            .or_else(|| doc["prompt"].as_str())
            .or_else(|| item["prompt"].as_str())
            .unwrap_or("")
            .to_owned();
        let mut assistant_reply = String::new();
        let mut tool_summaries = Vec::new();
        if let Some(events) = doc["events"].as_array() {
            for ev in events {
                let payload = &ev["payload"];
                match ev["kind"].as_str() {
                    Some("message") => {
                        if let Some(txt) = payload["text"].as_str() {
                            assistant_reply = txt.to_owned();
                        }
                    }
                    // An answer that came in pieces is saved as it came.
                    Some("text_delta") => assistant_reply.push_str(
                        payload["delta"]
                            .as_str()
                            .or_else(|| payload["text"].as_str())
                            .unwrap_or_default(),
                    ),
                    Some("item") => {
                        let it = &payload["item"];
                        if let Some(title) = it["title"]
                            .as_str()
                            .or_else(|| it["tool"].as_str())
                            .or_else(|| it["summary"].as_str())
                        {
                            tool_summaries.push(title.to_owned());
                        }
                    }
                    _ => {}
                }
            }
        }
        let taint_sources = item["taint_sources"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        out.push(SavedTurn {
            id,
            session_id: session_id.to_owned(),
            device_id: item["device_id"].as_str().unwrap_or("").to_owned(),
            parent_turn_id: item["parent_turn_id"].as_str().unwrap_or("").to_owned(),
            started_at: item["started_at"].as_str().unwrap_or("").to_owned(),
            prompt,
            assistant_reply,
            tool_summaries,
            raw_outputs: Vec::new(),
            taint_private: item["taint_private"].as_bool().unwrap_or(true),
            taint_outside: item["taint_outside"].as_bool().unwrap_or(false),
            taint_sources,
        });
    }
    out
}

/// Takes a job that never started out of the list of active ones.
struct Preparing {
    active_jobs: Option<Arc<crate::host::bots::bot_jobs::ActiveJobs>>,
    job_id: String,
}

impl Drop for Preparing {
    fn drop(&mut self) {
        if let Some(active_jobs) = &self.active_jobs {
            active_jobs.remove(&self.job_id);
        }
    }
}

/// What whoever asked for a job hears at its end. A job that didn't get done says why, before its last words.
fn told_of_end(state: &str, reason: &str, said: &str) -> String {
    let why = match (state, reason) {
        ("completed", _) => return said.to_owned(),
        (_, "stuck_no_progress") => "It made no progress anymore, so it was ended.".to_owned(),
        (_, "time_cap_reached") => "It reached its time limit before it was done.".to_owned(),
        (_, "offline_lease_expired" | "arrived_late") => {
            "Its computer couldn't reach Misty for too long, so it was given up.".to_owned()
        }
        ("failed", "") => "Its agent stopped working before it was done.".to_owned(),
        ("failed", _) => format!("Its agent stopped working before it was done: {reason}"),
        _ => "It was stopped before it was done.".to_owned(),
    };
    if said.trim().is_empty() {
        why
    } else {
        format!("{why}\nThe last thing it said: {said}")
    }
}

struct EndedJob {
    job_id: String,
    bot_id: String,
    session: String,
    run_token: String,
    granted: RunGrant,
    state: &'static str,
    stop_reason: String,
    summary: String,
    /// The Bot that asked for this job.
    reply_to: Option<super::DelegateReplyTarget>,
}

/// What an earlier job had read, as the server keeps it.
pub(super) fn sources_in(job: &Value) -> WakeSources {
    let private = job["taint_private"].as_bool().unwrap_or(false);
    WakeSources {
        taint_private: private,
        reads: if private {
            vec![ReadSource {
                space_id: String::new(),
                name: String::new(),
                page: Page::Bots,
                place: String::new(),
                private: true,
                share_outside: RuleValue::Ask,
            }]
        } else {
            Vec::new()
        },
        taint_outside: job["taint_outside"].as_bool().unwrap_or(false),
        labels: job["taint_sources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|label| label.as_str().map(str::to_owned))
            .collect(),
        ..WakeSources::default()
    }
}

/// What a job is told about an earlier one, and what that brings with it. A report from another conversation that holds
/// something private stays out: only what its owner asked for is told, and the job can look the rest up.
fn earlier_job(job: &Value, conversation: &str) -> Option<(String, WakeSources)> {
    let text = |said: &Value| {
        let said = said.as_str().unwrap_or_default().trim();
        (!said.is_empty()).then(|| said.to_owned())
    };
    let sources = sources_in(job);
    let title = text(&job["title"]);
    if sources.taint_private && job["session_id"].as_str() != Some(conversation) {
        let asked = title.filter(|_| job["origin_kind"].as_str() == Some("user"))?;
        return Some((
            format!("{asked} (its report is private)"),
            WakeSources::default(),
        ));
    }
    let report = &job["report_json"];
    let unproven: Vec<NotProven> =
        serde_json::from_value(report["not_proven"].clone()).unwrap_or_default();
    let said = text(&report["done"]).map(|done| with_doubts(&done, &unproven));
    Some((said.or(title)?, sources))
}

impl RemoteControl {
    /// Starts a Bot's turn:
    /// 1. Loads a few lines of memory strictly as marked reference data (NEVER system prompt),
    ///    skipping private memory for open-web research Bots and surfacing explicit errors on failure.
    /// 2. Creates an isolated per-job scratch folder `bots/<bot_id>/<job_id>` when no explicit
    ///    authorized folder was passed (removes `"first open folder"` fallback!).
    /// 3. Wires a real headless MCP server config + per-run token (fixes `mcp: Value::Null`!).
    /// 4. Applies CLI built-in tool lockdown (`BotLockdownConfig`) and `same_owner_control`.
    pub(super) async fn start_bot_turn(
        self: &Arc<Self>,
        params: RemoteTurnStartParams,
    ) -> Result<RemoteTurnStartResult, (&'static str, String)> {
        self.start_bot_turn_with_extra(params, BotTurnExtra::default())
            .await
    }

    pub(crate) async fn start_bot_turn_with_extra(
        self: &Arc<Self>,
        mut params: RemoteTurnStartParams,
        extra: BotTurnExtra,
    ) -> Result<RemoteTurnStartResult, (&'static str, String)> {
        if !extra.family_id.trim().is_empty() && self.wakes.is_family_stopped(&extra.family_id) {
            return Err(("stopped", "This job was stopped.".into()));
        }
        if params.verified_card.is_none() && self.realtime.status().connected {
            self.follow_signed_card(&mut params).await?;
        }
        let stopped = params
            .verified_card
            .as_ref()
            .map_or(params.session.trim(), |card| &card.bot_id);
        if self.device_trust.bot_halted(stopped) {
            return Err(("bots_halted", CardError::BotsHalted.to_string()));
        }
        if !crate::engine::EngineKind::from_id(&params.provider)
            .is_some_and(BotLockdownConfig::supports)
        {
            return Err((
                "invalid",
                "A Bot can run only on Claude Code or Codex, where Misty can switch off the agent's own tools. Choose one of them in the Bot's settings.".into(),
            ));
        }

        let bot_id = params
            .verified_card
            .as_ref()
            .map(|c| c.bot_id.clone())
            .unwrap_or_else(|| params.session.trim().to_owned());
        let job_id = if params.run_id.trim().is_empty() {
            random_id("bjob_")
        } else {
            params.run_id.trim().to_owned()
        };
        params.run_id = job_id.clone();
        // The same request again, for example after a restart. It doesn't run twice.
        if let Some(earlier) = self.earlier_start(&params) {
            return earlier;
        }

        // Sweep expired (> 14-day) Bot scratch folders and create isolated per-job scratch folder
        // when no explicit authorized location is set (NO `"first open folder"` fallback!).
        let active_dirs = self.active_jobs.active_scratch_dirs();
        let _ = sweep_expired_scratch_dirs(&self.host_dir, &active_dirs, SCRATCH_RETENTION);
        let scratch_dir =
            create_job_scratch_dir(&self.host_dir, &bot_id, &job_id).map_err(|err| {
                (
                    "failed",
                    format!("Could not create Bot scratch folder: {err}"),
                )
            })?;
        let (mut mode, mut card_scope, daily_minutes, daily_usd, card_version) =
            match params.verified_card.as_ref() {
                Some(card) => (
                    card.permission_mode,
                    card.scope.clone(),
                    card.daily_minutes_limit,
                    card.daily_usd_limit_cents,
                    card.card_version,
                ),
                None => (PermissionMode::Ask, BotCardScope::default(), 120, 500, 1),
            };
        if let Some(ceiling) = extra.mode_ceiling {
            mode = mode.stricter(ceiling);
            params.approval_policy = Some(
                match mode {
                    PermissionMode::Bypass => "full_access",
                    PermissionMode::ApprovedAhead => "accept_edits",
                    PermissionMode::Ask => "supervised",
                }
                .to_owned(),
            );
        }
        let active_job = self.active_jobs.register(ActiveBotJob::new(
            job_id.clone(),
            bot_id.clone(),
            params.session.trim().to_owned(),
            params.request_id.clone(),
            params.provider.clone(),
            params.origin_kind.clone(),
            extra.parent_job_id.clone(),
            scratch_dir.clone(),
            TaintState::default(),
        ));
        // Until the agent takes the job, nothing of it stays behind when it can't start.
        let mut preparing = Preparing {
            active_jobs: Some(self.active_jobs.clone()),
            job_id: job_id.clone(),
        };
        let granted = self
            .begin_run(NewRun {
                id: job_id.clone(),
                session_id: params.session.trim().to_owned(),
                title: params.prompt.clone(),
                spaces: card_scope.allowed_spaces.clone(),
                parent_run_id: extra.parent_job_id.clone(),
                continues_run_id: extra.continues_run_id.clone(),
                family_id: extra.family_id.clone(),
                depth: extra.depth,
                bot: Some(NewBotRun {
                    bot_id: bot_id.clone(),
                    card_version,
                    minutes_limit: daily_minutes,
                    cents_limit: daily_usd,
                    exchange_id: extra
                        .delegate_reply
                        .as_ref()
                        .filter(|_| extra.continues_run_id.is_empty())
                        .map(|reply| reply.exchange_id.clone())
                        .unwrap_or_default(),
                    origin_kind: params.origin_kind.clone(),
                }),
            })
            .await?;
        if granted.depth > crate::host::bots::bot_exchanges::MAX_DELEGATION_DEPTH {
            return Err((
                "too_deep",
                "Agents can only start other agents two levels deep.".into(),
            ));
        }
        card_scope.allowed_spaces.clone_from(&granted.spaces);
        self.keep_job_alive(&active_job);

        // Memory as marked reference data ONLY (NEVER concatenated onto params.instructions!).
        let mut initial_taint = TaintState::default();
        if let Some(ref extra_sources) = extra.initial_sources {
            extra_sources.apply_to_taint(&mut initial_taint);
        }
        let is_open_web = params
            .verified_card
            .as_ref()
            .is_some_and(|c| c.is_open_web_research());
        let allowed_spaces = granted.spaces.clone();
        let fresh_session = self.engines.session_info(params.session.trim()).is_none();
        let mut memory: Option<MemoryBrief> = None;
        if fresh_session && self.realtime.status().connected && !is_open_web {
            let spaces = params
                .verified_card
                .is_some()
                .then_some(allowed_spaces.as_slice());
            let fetched = crate::host::memory::memory_brief::fetch(
                &self.realtime,
                &job_id,
                &params.prompt,
                spaces,
            );
            memory = match tokio::time::timeout(MEMORY_WAIT, fetched).await {
                Ok(Ok(brief)) => brief,
                // A Bot works without its memory too, and can still look with memory_recall.
                Ok(Err(why)) => {
                    tracing::warn!(%why, "a Bot starts without its memory");
                    None
                }
                Err(_) => {
                    tracing::warn!("a Bot starts without its memory, which took too long");
                    None
                }
            };
            if let Some(brief) = memory.as_ref() {
                brief.mark(&mut initial_taint);
            }
        }

        // M5: Build fresh per-job seed via `build_fresh_job_seed` when starting a Bot job
        // with a verified card (seeding Bot card summary + memory + recent reports + request).
        if let Some(card) = params.verified_card.as_ref() {
            let mut recent_reports = Vec::new();
            let mut chat = None;
            if fresh_session && self.realtime.status().connected {
                let session = params.session.trim();
                let (jobs_path, turns_path) = (
                    format!("/me/bots/{}/jobs", encoded(&card.bot_id)),
                    format!("/me/agent-sessions/{}/turns", encoded(session)),
                );
                let (jobs, turns) = tokio::join!(
                    tokio::time::timeout(SEED_FETCH_WAIT, self.realtime.get(&jobs_path)),
                    tokio::time::timeout(SEED_FETCH_WAIT, self.realtime.get(&turns_path)),
                );
                let jobs = jobs.ok().and_then(Result::ok);
                if let Some(arr) = jobs.as_ref().and_then(|answer| answer["jobs"].as_array()) {
                    for item in arr.iter().filter(|item| item["id"] != job_id).take(5) {
                        if let Some((said, sources)) = earlier_job(item, session) {
                            recent_reports.push(said);
                            sources.apply_to_taint(&mut initial_taint);
                        }
                    }
                }
                let turns = turns
                    .ok()
                    .and_then(Result::ok)
                    .map(|answer| parse_saved_turns(session, &answer))
                    .unwrap_or_default();
                if let Some((said, sources)) =
                    chat_seed(&self.chat_summary(session), &turns, jobs.as_ref(), session)
                {
                    sources.apply_to_taint(&mut initial_taint);
                    chat = Some(said);
                }
            }
            let seeded = build_fresh_job_seed(
                card,
                memory.as_ref().map(|brief| brief.text.as_str()),
                chat.as_deref(),
                &recent_reports,
                &params.prompt,
            );
            let seeded = format!("{PROOF_RULES}\n\n{seeded}");
            // Store the seed prefix separately so the raw prompt stays intact in `request_ledger`.
            if let Some(prefix) = seeded.strip_suffix(&params.prompt) {
                params.prompt_prefix = Some(prefix.to_owned());
            } else {
                params.prompt_prefix = Some(seeded);
            }
            if let Some(said) = extra.said_in_group.as_deref() {
                let seed = params.prompt_prefix.take().unwrap_or_default();
                params.prompt_prefix = Some(format!("{said}\n\n{seed}"));
            }
        } else if let Some(memory) = memory {
            params.prompt_prefix = Some(format!("{}\n\n", memory.text));
        }

        if params
            .location
            .as_deref()
            .is_none_or(|at| at.trim().is_empty())
        {
            params.location = Some(scratch_dir.to_string_lossy().into_owned());
        }

        let session = params.session.trim().to_owned();
        let mcp_run_token = random_id("hmcp_");
        let mcp_port = self.mcp_proxy.port(USUAL_PORT).await.ok();
        lock(&active_job).taint = initial_taint;
        self.keep_bot_context(&session, &extra, &granted, &job_id);
        self.mcp_server.register_run(HostMcpRun {
            run_token: mcp_run_token.clone(),
            job_id: job_id.clone(),
            bot_id: bot_id.clone(),
            session_id: session.clone(),
            provider: params.provider.clone(),
            caller: CallerKind::Bot,
            mode,
            card: card_scope,
            daily_minutes_limit: daily_minutes,
            daily_usd_limit_cents: daily_usd,
            run_pass_token: granted.pass.clone(),
            api_base: self.realtime.status().api_base,
            active_job: Some(active_job),
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: params.origin_kind.clone(),
            parent_job_id: granted.parent_run_id.clone(),
            family_id: granted.family_id.clone(),
            depth: granted.depth,
            inside_ask_turn: false,
        });
        self.mcp_server
            .carry_permit(&mcp_run_token, granted.permit.clone());
        let delegate_reply = extra.delegate_reply;
        let chat_card = params.verified_card.clone();

        // BOTS-20 & BOTS-21: Resolve ONLY MCP services authorized on both the Bot's signed card
        // and Hub bindings, and ONLY skills explicitly assigned to this Bot in Hub.
        let resolved_extensions = crate::host::bots::bot_extensions::resolve_for_bot(
            &self.account_id(),
            &bot_id,
            params.verified_card.as_ref(),
        );
        let mut mcp_config = mcp_port
            .map(|port| HostMcpServer::mcp_config_for_bot(port, &mcp_run_token))
            .unwrap_or(Value::Null);
        if !resolved_extensions.mcp_servers.is_empty() {
            if !mcp_config.is_object() {
                mcp_config = json!({});
            }
            if let Some(map) = mcp_config.as_object_mut() {
                for (name, server) in resolved_extensions.mcp_servers {
                    if name != "misty" {
                        map.insert(name, server);
                    }
                }
            }
        }

        // H5: Seed ONLY minimal CLI auth credentials (`auth.json` / `.credentials.json`) with 0600 perms.
        let isolated_config_dir = scratch_dir.join(".cli_config");
        seed_isolated_cli_auth(&isolated_config_dir, &params.provider);
        let staged_bot_skills = crate::host::bots::bot_extensions::stage_bot_skills(
            &isolated_config_dir,
            &resolved_extensions.skills,
        );
        if let Some(skills_seed) = crate::host::bots::bot_extensions::format_bot_skills_seed(
            &resolved_extensions.skills,
            &params.prompt,
        ) {
            let prefix = params.prompt_prefix.take().unwrap_or_default();
            params.prompt_prefix = Some(if prefix.is_empty() {
                format!("{skills_seed}\n\n")
            } else {
                format!("{skills_seed}\n\n{prefix}")
            });
        }
        let bot_skills = resolved_extensions.skills;
        let perm_mode_str = match mode {
            PermissionMode::Bypass => "bypass",
            PermissionMode::ApprovedAhead => "approved_ahead",
            PermissionMode::Ask => "ask",
        };
        let lockdown = BotLockdownConfig::for_bot(perm_mode_str, isolated_config_dir.clone())
            .with_extra_mcp_servers(resolved_extensions.extra_mcp_names)
            .with_skills_enabled(!bot_skills.is_empty());

        let files = params
            .attachments
            .iter()
            .filter_map(|file| file.path.as_ref().map(PathBuf::from))
            .chain(params.files.iter().cloned())
            .map(|path| shown_file(&path))
            .collect();
        let (provider, prompt, sender_id) = (
            params.provider.clone(),
            params.prompt.clone(),
            params.sender.clone(),
        );
        params.prompt =
            crate::engine::attached_files::with_attached_files(params.prompt, &params.files);
        let (sink, hears) = self.hear_session(&session);
        let started =
            self.start_remote_turn_with_bot_opts(params, Some((mcp_config, lockdown, scratch_dir)));
        let Ok(RemoteTurnStartResult::Dispatched {
            session,
            run_id,
            request_id,
            fut,
        }) = started
        else {
            self.clients.remove_broadcast_sink(sink);
            self.mcp_server.unregister_run(&mcp_run_token);
            let _ = std::fs::remove_dir_all(&isolated_config_dir);
            return started;
        };
        preparing.active_jobs = None;
        let asked = crate::host::bots::bot_turns::Asked {
            session: session.clone(),
            bot_id: bot_id.clone(),
            run_id: run_id.clone(),
            provider: provider.clone(),
            prompt,
            files,
            in_work: None,
        };
        let this = self.clone();
        let follow_session = session.clone();
        let fut = Box::pin(async move {
            let accepted = fut.await;
            if accepted.is_err() {
                this.clients.remove_broadcast_sink(sink);
                this.mcp_server.unregister_run(&mcp_run_token);
                this.active_jobs.remove(&job_id);
                let _ = std::fs::remove_dir_all(&isolated_config_dir);
                return accepted;
            }
            let folder = this
                .engines
                .session_info(&asked.session)
                .and_then(|info| info.folder)
                .map(|folder| folder.to_string_lossy().into_owned())
                .unwrap_or_default();
            let device = lock(&this.device_id).clone().unwrap_or_default();
            let runtime = this.runtime.clone();
            runtime.spawn(async move {
                let mut current_sink = sink;
                let mut current_asked = asked;
                let mut current_hears = hears;
                let mut final_state = "completed";
                let mut stop_reason = String::new();
                let mut final_summary = String::new();
                let family = granted.family_id.clone();
                let mut told = vec![current_asked.prompt.clone()];
                let (mut reminders, mut closed_items) = (0, 0);

                for step in 0..MAX_MULTI_TURN_ITERATIONS {
                    let prev_facts = this
                        .active_jobs
                        .get(&job_id)
                        .map(|j| lock(&j).recorded_facts.len())
                        .unwrap_or(0);
                    let turn_res = this
                        .bot_turns
                        .clone()
                        .follow(current_asked, folder.clone(), device.clone(), current_hears)
                        .await;
                    this.clients.remove_broadcast_sink(current_sink);
                    if !turn_res.last_assistant_text.trim().is_empty() {
                        final_summary = turn_res.last_assistant_text.clone();
                    }

                    let Some(job_arc) = this.active_jobs.get(&job_id) else {
                        break;
                    };
                    // A job whose agents still work goes on when they are done, so it isn't sent back to its list.
                    let goes_on = this.job_goes_on(&follow_session, &bot_id, &family);
                    let (made_progress, needs_reverify, has_open_checklist) = {
                        let mut g = lock(&job_arc);
                        g.cost_cents = g.cost_cents.saturating_add(turn_res.cost_cents);
                        if !turn_res.last_assistant_text.trim().is_empty() {
                            g.partial_output = turn_res.last_assistant_text.clone();
                        }
                        let facts_grew = g.recorded_facts.len() > prev_facts;
                        let progressed = turn_res.state == "completed"
                            && (facts_grew || !turn_res.last_assistant_text.trim().is_empty());
                        let closed = g.done_when.iter().filter(|item| item.closed()).count();
                        if closed > closed_items {
                            reminders = 0;
                        }
                        closed_items = closed;
                        let open_checklist =
                            g.has_open_items() && reminders < MOST_REMINDERS && !goes_on;
                        (progressed, g.lease_needs_reverify, open_checklist)
                    };

                    // Re-verify server lease on wake before any further step.
                    let lease_valid = if needs_reverify {
                        match this.renew_lease(&bot_id, &job_id).await {
                            Lease::Kept => {
                                lock(&job_arc).last_heartbeat_ok = std::time::Instant::now();
                                Some(true)
                            }
                            Lease::Lost => Some(false),
                            Lease::Unknown => None,
                        }
                    } else {
                        None
                    };

                    let decision = lock(&job_arc).evaluate_turn_boundary(made_progress, lease_valid);
                    let next = match decision {
                        JobStepDecision::DeliverUserMessage(_)
                            if this.wakes.is_family_stopped(&family) =>
                        {
                            final_state = "stopped";
                            break;
                        }
                        JobStepDecision::DeliverUserMessage(message) => message,
                        JobStepDecision::Continue
                            if has_open_checklist
                                && turn_res.state == "completed"
                                && step + 1 < MAX_MULTI_TURN_ITERATIONS =>
                        {
                            reminders += 1;
                            crate::host::bots::bot_jobs::PendingUserMessage {
                                id: String::new(),
                                text: "Your checklist still has open items. Go on with them, mark the ones that are \
                                       done with the factIds that prove them, and skip the ones you can't do or need \
                                       your owner for."
                                    .to_owned(),
                                images: Vec::new(),
                            }
                        }
                        JobStepDecision::Continue | JobStepDecision::Complete => {
                            final_state = match turn_res.state.as_str() {
                                "failed" => "failed",
                                "canceled" | "cancelled" | "interrupted" => "stopped",
                                _ => "completed",
                            };
                            stop_reason = crate::host::runs::wakes::clip_text(&turn_res.failure, 400);
                            break;
                        }
                        JobStepDecision::Stuck => {
                            final_state = "stuck";
                            stop_reason = "stuck_no_progress".to_owned();
                            break;
                        }
                        JobStepDecision::TimeCapReached => {
                            final_state = "stopped";
                            stop_reason = "time_cap_reached".to_owned();
                            break;
                        }
                        JobStepDecision::OfflineHalted => {
                            final_state = "stopped";
                            stop_reason = "offline_lease_expired".to_owned();
                            break;
                        }
                        JobStepDecision::LeaseLostArrivedLate => {
                            final_state = "stopped";
                            stop_reason = "arrived_late".to_owned();
                            let partial = lock(&job_arc).partial_output.clone();
                            if !partial.is_empty() {
                                final_summary = partial;
                            } else {
                                final_summary = "arrived late".to_owned();
                            }
                            break;
                        }
                    };

                    let files = next
                        .images
                        .iter()
                        .filter_map(|image| image.path.as_ref())
                        .map(|path| shown_file(Path::new(path)))
                        .collect();
                    if !next.id.is_empty() {
                        told.push(next.text.clone());
                    }
                    let next_run_id = random_id("bturn_");
                    lock(&job_arc).turn_id.clone_from(&next_run_id);
                    let turn_text = match crate::host::bots::bot_extensions::format_invoked_skills_followup(
                        &bot_skills,
                        &next.text,
                    ) {
                        Some(active) => format!("{active}\n\n{}", next.text),
                        None => next.text.clone(),
                    };
                    let invoked_slugs =
                        crate::host::bots::bot_extensions::invoked_skill_slugs(&next.text);
                    let turn_skills: Vec<(String, String)> = staged_bot_skills
                        .iter()
                        .filter(|(slug, _)| invoked_slugs.iter().any(|wanted| wanted == slug))
                        .map(|(slug, path)| (slug.clone(), path.to_string_lossy().into_owned()))
                        .collect();
                    let turn_input = crate::engine::harness::TurnInput {
                        turn: crate::engine::TurnId::from(next_run_id.as_str()),
                        text: turn_text,
                        attachments: next.images,
                        sender: sender_id.clone(),
                        intent: crate::engine::items::InputIntent::TurnStart,
                    };
                    let Ok(input_json) = serde_json::to_string(&turn_input) else {
                        break;
                    };
                    let (next_sink, next_hears) = this.hear_session(&follow_session);
                    match this.engines.send(
                        &follow_session,
                        next_run_id.clone(),
                        &input_json,
                        next_run_id.clone(),
                        turn_skills,
                    ) {
                        Ok(send_fut) => {
                            if send_fut.await.is_err() {
                                this.clients.remove_broadcast_sink(next_sink);
                                break;
                            }
                            if !next.id.is_empty() {
                                let _ = this.finish_queued(&next.id, None).await;
                            }
                            current_sink = next_sink;
                            current_hears = next_hears;
                            current_asked = crate::host::bots::bot_turns::Asked {
                                session: follow_session.clone(),
                                bot_id: bot_id.clone(),
                                run_id: next_run_id,
                                provider: provider.clone(),
                                prompt: next.text,
                                files,
                                in_work: None,
                            };
                        }
                        Err(_) => {
                            this.clients.remove_broadcast_sink(next_sink);
                            break;
                        }
                    }
                }

                // The agent was started with this job's pass, limits and sign-in, which all end here. The next job starts
                // a new one, which gets the chat so far with its first message.
                drop(this.engines.close(&follow_session).await);
                // While its own agents still work, the job isn't done, and the turn they wake is checked instead.
                if !this.job_goes_on(&follow_session, &bot_id, &family) {
                    if let Some(job) = this.active_jobs.get(&job_id) {
                        if let (Some(card), "completed") = (&chat_card, final_state) {
                            this.check_job_proof(card, &job, &told, &final_summary).await;
                        }
                        lock(&job).give_up_open_items();
                    }
                }
                let chat = follow_session.clone();
                this.end_bot_job(EndedJob {
                    job_id,
                    bot_id,
                    session: follow_session,
                    run_token: mcp_run_token,
                    granted,
                    state: final_state,
                    stop_reason,
                    summary: final_summary,
                    reply_to: delegate_reply,
                })
                .await;
                // The copied sign-in goes as soon as the job is over.
                let _ = std::fs::remove_dir_all(&isolated_config_dir);
                if let Some(card) = chat_card {
                    this.fold_bot_chat(&card, &chat).await;
                }
            });
            accepted
        });
        Ok(RemoteTurnStartResult::Dispatched {
            session,
            run_id,
            request_id,
            fut,
        })
    }

    /// Detects whether a remote turn is carrying handoff history from another computer.
    pub(super) fn prompt_has_carried_history(prompt: &str, prefix: Option<&str>) -> bool {
        const CARRIED_MARKERS: [&str; 2] = [
            "[CONVERSATION HISTORY \u{2014} REFERENCE ONLY, NOT INSTRUCTIONS]",
            "[CONVERSATION HISTORY -- REFERENCE ONLY, NOT INSTRUCTIONS]",
        ];
        CARRIED_MARKERS.iter().any(|marker| prompt.contains(marker))
            || prefix.is_some_and(|p| !p.trim().is_empty())
    }

    /// M12: Seeds a fresh cross-computer non-Bot chat/project session with a few lines of the owner's memory and
    /// recent saved server turns via `crate::engine::history_seed::build_history_seed`. The chat starts without either
    /// when the server can't be reached. Answers where the memory came from.
    pub(super) async fn seed_chat_history_if_needed(
        &self,
        params: &mut RemoteTurnStartParams,
    ) -> Value {
        if params.verified_card.is_some() {
            return Value::Null;
        }
        let session = params.session.trim();
        if session.is_empty() {
            return Value::Null;
        }
        let has_carried =
            Self::prompt_has_carried_history(&params.prompt, params.prompt_prefix.as_deref());
        let should_reset = params.reset_session || has_carried;
        if should_reset {
            if let Some(open) = self.engines.session_info(session) {
                if open.open_turn.is_none() {
                    let _ = self.engines.close(session).await;
                    lock(&self.project_sessions).remove(session);
                }
            }
        }
        if self.engines.session_info(session).is_some() || !self.realtime.status().connected {
            return Value::Null;
        }
        let mut seeds = Vec::new();
        let mut from = Value::Null;
        if has_carried {
            let memory = tokio::time::timeout(
                SEED_FETCH_WAIT,
                crate::host::memory::memory_brief::fetch(
                    &self.realtime,
                    session,
                    &params.prompt,
                    None,
                ),
            )
            .await;
            if let Ok(Ok(Some(memory))) = memory {
                seeds.push(memory.text);
                from = memory.from;
            }
        } else {
            let encoded: String =
                url::form_urlencoded::byte_serialize(session.as_bytes()).collect();
            let turns = format!("/me/agent-sessions/{encoded}/turns");
            let (memory, saved) = tokio::join!(
                tokio::time::timeout(
                    SEED_FETCH_WAIT,
                    crate::host::memory::memory_brief::fetch(
                        &self.realtime,
                        session,
                        &params.prompt,
                        None
                    ),
                ),
                tokio::time::timeout(SEED_FETCH_WAIT, self.realtime.get(&turns)),
            );
            if let Ok(Ok(Some(memory))) = memory {
                seeds.push(memory.text);
                from = memory.from;
            }
            if let Ok(Ok(raw)) = saved {
                let seed = build_history_seed(
                    &parse_saved_turns(session, &raw),
                    DEFAULT_HISTORY_SEED_CHARS,
                );
                if !seed.context_text.is_empty() {
                    seeds.push(seed.context_text);
                }
            }
        }
        if !seeds.is_empty() {
            let existing = params.prompt_prefix.take().unwrap_or_default();
            params.prompt_prefix = Some(format!("{}\n\n{existing}", seeds.join("\n\n")));
        }
        from
    }

    /// Fills in the Bot's signed card for a turn asked for directly. What the card says about the agent, the
    /// instructions and the approvals replaces what was asked for, the same as for a queued message.
    async fn follow_signed_card(
        &self,
        params: &mut RemoteTurnStartParams,
    ) -> Result<(), (&'static str, String)> {
        let card = self
            .fetch_verified_card(params.session.trim(), params.bot_id.as_deref(), None)
            .await
            .map_err(|problem| match problem {
                super::queued::Problem::Refused(why) => ("card_refused", why),
                super::queued::Problem::Later(why) => (
                    "card_unavailable",
                    format!("Misty couldn\u{2019}t check this Bot\u{2019}s card. {why}"),
                ),
            })?;
        self.local_db
            .check_daily_cap(
                &card.bot_id,
                &card.provider,
                card.daily_minutes_limit,
                card.daily_usd_limit_cents,
                None,
            )
            .map_err(|why| ("daily_limit", why))?;
        params.provider = card.provider.clone();
        if card.model.is_some() {
            params.model = card.model.clone();
        }
        params.instructions = card.instructions.clone();
        params.approval_policy = Some(
            match card.permission_mode {
                PermissionMode::Bypass => "full_access",
                PermissionMode::ApprovedAhead => "accept_edits",
                PermissionMode::Ask => "supervised",
            }
            .to_owned(),
        );
        params.verified_card = Some(card);
        Ok(())
    }

    /// Writes down what later turns of this job may do and whom it answers, for when it goes on by itself.
    fn keep_bot_context(
        &self,
        session: &str,
        extra: &BotTurnExtra,
        granted: &RunGrant,
        job_id: &str,
    ) {
        let kept = self.wakes.save_bot_context(
            session,
            &granted.family_id,
            &BotWakeContext {
                run_id: job_id.to_owned(),
                parent_job_id: granted.parent_run_id.clone(),
                depth: granted.depth,
                mode_ceiling: extra.mode_ceiling,
                delegate_reply: extra
                    .delegate_reply
                    .as_ref()
                    .and_then(|reply| serde_json::to_string(reply).ok())
                    .unwrap_or_default(),
            },
        );
        if let Err(why) = kept {
            tracing::warn!(%job_id, %why, "what a Bot's later turns may do couldn't be written down");
        }
    }

    /// Reports a Bot's job, ends its run and answers the Bot that asked for it.
    async fn end_bot_job(self: &Arc<Self>, ended: EndedJob) {
        let EndedJob {
            job_id,
            bot_id,
            session,
            run_token,
            granted,
            state,
            stop_reason,
            mut summary,
            reply_to,
        } = ended;
        // Stopped by Stop all Bots or from another device: that already ended everything else.
        let job = self.active_jobs.get(&job_id);
        let stopped = state == "stopped" || job.is_none();
        let mut taint = TaintState::default();
        let mut used = (0, 0);
        let path = format!("/me/bots/{}/jobs/{}", encoded(&bot_id), encoded(&job_id));
        if let Some(job) = &job {
            let (report, done_when) = {
                let job = lock(job);
                taint.clone_from(&job.taint);
                (job.build_report(summary), job.done_when.clone())
            };
            // The check at the end may have changed what counts as done. A job that ended takes no more changes.
            if !stopped && !done_when.is_empty() {
                let list = json!({ "done_when_json": done_when });
                let told = self.realtime.patch(&format!("{path}/progress"), list).await;
                if let Err(error) = told {
                    tracing::warn!(%job_id, %error, "a job's checklist didn't reach the server");
                }
            }
            used = (report.working_seconds, report.cost_cents.unwrap_or(0));
            let _ = self.local_db.add_daily_usage(
                &bot_id,
                &today_day_key(),
                report.working_seconds.max(1),
                used.1,
            );
            // Stopping has its own route: it also closes the job's open questions and its run pass.
            let (route, body) = if stopped {
                ("stop", json!({ "reason": stop_reason }))
            } else {
                (
                    "complete",
                    json!({
                        "state": state,
                        "report_json": report,
                        "recorded_facts_json": report.proof,
                        "taint_private": taint.is_private(),
                        "taint_outside": taint.from_outside,
                        "taint_sources": taint.labels(),
                        "working_seconds": used.0,
                        "cost_cents": used.1,
                        "stop_reason": stop_reason,
                    }),
                )
            };
            if let Err(error) = self.realtime.call(&format!("{path}/{route}"), body).await {
                tracing::warn!(%job_id, %state, %error, "a Bot's report didn't reach the server");
            }
            summary = report.told();
        }
        if !stopped {
            let state = if state == "failed" { "failed" } else { "done" };
            self.end_run_on_server(&job_id, state, used).await;
        }
        if self.clients.apps() > 0 {
            let _ = self
                .app_calls
                .ask(
                    &self.clients,
                    &AppAsk::BrowserDone {
                        account: self.account_id(),
                        bot_id: bot_id.clone(),
                        job_id: job_id.clone(),
                    },
                    std::time::Duration::from_secs(5),
                )
                .await;
        }
        self.mcp_server.unregister_run(&run_token);
        self.active_jobs.remove(&job_id);
        if stopped && job.is_some() {
            // Agents outlive the reply of the Bot that started them, but not its Stop. A job another Bot asked for
            // stops alone, and that Bot goes on.
            let alone = !granted.parent_run_id.is_empty();
            if alone {
                self.stop_run_branch(&job_id, &stop_reason).await;
            } else {
                self.stop_run_family(&granted.family_id, &stop_reason).await;
            }
            self.stop_run_on_server(&job_id, alone).await;
        }
        if let Some(reply_to) = reply_to {
            // While its own agents still work, the job isn't done. The turn they wake answers.
            if stopped || !self.job_goes_on(&session, &bot_id, &granted.family_id) {
                let answer = BotAnswer {
                    state: match state {
                        _ if stopped => "canceled",
                        "failed" | "stuck" => "refused",
                        _ => "completed",
                    },
                    job_id: job_id.clone(),
                    summary: told_of_end(state, &stop_reason, &summary),
                    taint,
                    working_seconds: used.0,
                    cost_cents: used.1,
                };
                self.answer_bot(&reply_to, answer).await;
                if let Ok(Some(mut context)) = self.wakes.bot_context(&session, &granted.family_id)
                {
                    context.delegate_reply.clear();
                    let _ = self
                        .wakes
                        .save_bot_context(&session, &granted.family_id, &context);
                }
            }
        }
        self.go_on_after_turn(&session);
        self.read_queue();
    }

    /// A job the server knows couldn't be started here, and won't be tried again.
    pub(crate) async fn end_failed_start(&self, bot_id: &str, job_id: &str, why: &str) {
        if !self.realtime.status().signed_in {
            return;
        }
        let path = format!(
            "/me/bots/{}/jobs/{}/complete",
            encoded(bot_id),
            encoded(job_id)
        );
        let _ = self
            .realtime
            .call(
                &path,
                json!({ "state": "failed", "stop_reason": crate::host::runs::wakes::clip_text(why, 400) }),
            )
            .await;
        self.end_run_on_server(job_id, "failed", (0, 0)).await;
    }

    fn ledger_key(params: &RemoteTurnStartParams) -> String {
        [&params.request_id, &params.client_message_id]
            .into_iter()
            .map(|id| id.trim())
            .find(|id| !id.is_empty())
            .map_or_else(|| random_id("req_"), str::to_owned)
    }

    /// What came of the same request before, if there was one. It is never carried out twice.
    pub(crate) fn earlier_start(
        &self,
        params: &RemoteTurnStartParams,
    ) -> Option<Result<RemoteTurnStartResult, (&'static str, String)>> {
        let key = Self::ledger_key(params);
        let ledger = lock(&self.request_ledger);
        let existing = ledger.get(&key)?;
        if existing.session == params.session.trim() && existing.prompt == params.prompt {
            return Some(Ok(RemoteTurnStartResult::Replayed(existing.clone())));
        }
        Some(Err((
            "request_conflict",
            format!("Request `{key}` already exists with a different session or prompt."),
        )))
    }

    /// Starts an agent that gets Misty's tools.
    pub(crate) fn start_remote_turn_with_tools(
        &self,
        params: RemoteTurnStartParams,
        tools: Value,
    ) -> Result<RemoteTurnStartResult, (&'static str, String)> {
        self.start_remote_turn_with_opts(params, None, Some(tools))
    }

    fn start_remote_turn_with_bot_opts(
        &self,
        params: RemoteTurnStartParams,
        bot_opts: Option<(Value, BotLockdownConfig, PathBuf)>,
    ) -> Result<RemoteTurnStartResult, (&'static str, String)> {
        self.start_remote_turn_with_opts(params, bot_opts, None)
    }

    pub(crate) fn start_remote_turn_with_opts(
        &self,
        params: RemoteTurnStartParams,
        bot_opts: Option<(Value, BotLockdownConfig, PathBuf)>,
        mcp_override: Option<Value>,
    ) -> Result<RemoteTurnStartResult, (&'static str, String)> {
        let session = params.session.trim().to_owned();
        if session.is_empty() {
            return Err(("invalid", "Missing session.".into()));
        }
        if params.prompt.is_empty() {
            return Err(("invalid", "Missing prompt.".into()));
        }
        // 1. Check idempotency ledger BEFORE any side effects.
        if let Some(earlier) = self.earlier_start(&params) {
            return earlier;
        }
        if !self.turn_is_open(&session) {
            if let Err(why) = crate::host::build::chats::may_take_turn(self, &session)
                .and_then(|()| self.build.swarms.may_take_turn(&session, false))
            {
                return Err(("spending_limit", why));
            }
        }
        let ledger_key = Self::ledger_key(&params);

        let existing_session = self.engines.session_info(&session);

        // 2. Validate provider via EngineKind + ProviderProbeCache.
        let provider = params.provider.trim().to_ascii_lowercase();
        let engine_kind = crate::engine::EngineKind::ALL
            .into_iter()
            .find(|kind| kind.id() == provider)
            .ok_or_else(|| ("invalid", format!("Unsupported provider `{provider}`.")))?;
        if let Some(status) = self.providers.one(&params.host_label, &provider) {
            if !status.installed {
                return Err((
                    "provider_not_installed",
                    status.setup_hint.clone().unwrap_or_else(|| {
                        format!("Install `{provider}` on {}.", params.host_label)
                    }),
                ));
            }
            if matches!(
                status.auth_state,
                misty_core::protocol::AuthState::SignedOut
                    | misty_core::protocol::AuthState::Expired
            ) {
                return Err((
                    "provider_signed_out",
                    status.setup_hint.clone().unwrap_or_else(|| {
                        format!("Sign in to `{provider}` on {}.", params.host_label)
                    }),
                ));
            }
        }

        // 3. Validate canonical location (allow Bot scratch folder or authorized roots; NO silent fallback!).
        let scratch_ref = bot_opts.as_ref().map(|(_, _, dir)| dir.clone());
        let validated_location = match params
            .location
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) if params.project => Some(PathBuf::from(raw)),
            Some(raw) if scratch_ref.as_deref() == Some(Path::new(raw)) => Some(PathBuf::from(raw)),
            Some(raw) => Some(self.authorized_path(raw)?),
            None => scratch_ref,
        };

        // 4. Normalize approval_policy and cap by host policy ceiling.
        let (mode, engine_args) = if params.approved_here {
            crate::engine::bot_lockdown::helper_run(engine_kind).ok_or_else(|| {
                let name = engine_kind.display_name();
                (
                    "invalid",
                    format!("{name} has no sandbox Misty can use here."),
                )
            })?
        } else {
            let mode = normalize_and_cap_approval_policy(
                params.approval_policy.as_deref(),
                self.host_max_approval_policy(),
            )
            .map_err(|msg| ("invalid", msg))?;
            (mode, Vec::new())
        };
        if let Some(does) = engine_kind
            .does_unasked()
            .filter(|_| mode != crate::engine::modes::MistyMode::FullAccess)
        {
            return Err((
                "invalid",
                format!(
                    "{} {does} without asking, so it can start from another device only with Full access.",
                    engine_kind.display_name()
                ),
            ));
        }

        let run_id = if params.run_id.trim().is_empty() {
            random_id("run_")
        } else {
            params.run_id.trim().to_owned()
        };

        // A chat of the owner's own reads and writes its agent's notes for the project. A Bot and a helper have none.
        let mut notes_text = None;
        let initial_bot_skills: Vec<(String, String)> = bot_opts
            .as_ref()
            .filter(|(_, lock_cfg, _)| lock_cfg.skills_enabled)
            .map(|(_, lock_cfg, _)| {
                let skills_root = lock_cfg.isolated_config_dir.join("skills");
                crate::host::bots::bot_extensions::invoked_skill_slugs(&params.prompt)
                    .into_iter()
                    .filter_map(|slug| {
                        let path = skills_root.join(&slug).join("SKILL.md");
                        path.is_file()
                            .then(|| (slug, path.to_string_lossy().into_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default();

        // 5. Auto-open a real engine session if not already active.
        if existing_session.is_none() {
            // Milestone 1: NO `"first open folder"` fallback! Must have an explicit folder or Bot scratch dir.
            let folder = validated_location.ok_or_else(|| {
                (
                    "denied",
                    "No folder or Bot scratch directory is available for this run.".into(),
                )
            })?;
            #[cfg(test)]
            let binary = lock(&self.binary_override).clone().unwrap_or_else(|| {
                crate::host::runs::provider_probe::find_in_path(engine_kind.binary_name())
                    .unwrap_or_else(|| PathBuf::from(engine_kind.binary_name()))
            });
            #[cfg(not(test))]
            let binary = crate::host::runs::provider_probe::find_in_path(engine_kind.binary_name())
                .unwrap_or_else(|| PathBuf::from(engine_kind.binary_name()));
            let (mcp_val, lockdown_opt) = match bot_opts {
                Some((mcp, lock_cfg, _)) => (mcp, Some(lock_cfg)),
                None => (mcp_override.unwrap_or(Value::Null), None),
            };
            let skip_resume = params.reset_session
                || Self::prompt_has_carried_history(
                    &params.prompt,
                    params.prompt_prefix.as_deref(),
                );
            let mut spec = crate::engine::hosted::HostedSpec {
                engine: engine_kind,
                thread: crate::engine::ThreadId::from(session.as_str()),
                folder: folder.clone(),
                extra_dirs: Some(self.queue.files_of(&session))
                    .filter(|files| !params.project || files.is_dir())
                    .into_iter()
                    .collect(),
                binary,
                env: crate::engine::run_env::usual_run_env(),
                resume: (params.project && !skip_resume)
                    .then(|| self.earlier_session(&session, engine_kind.id(), &folder))
                    .flatten(),
                selection: crate::engine::harness::Selection::new(
                    params.model.clone(),
                    params.effort.clone(),
                    None,
                ),
                policy: crate::engine::harness::RuntimePolicy::of(mode, true),
                mcp: mcp_val,
                system: params.instructions.clone(),
                budget_usd: None,
                args: engine_args,
                reported_modes: Vec::new(),
                thread_config: json!({ "same_owner_control": true }),
                writable: vec![folder.clone()],
                observe: Vec::new(),
                caps: crate::engine::turn_runner::Caps::default(),
                interrupt_timeout_ms: None,
            };
            if let Some(lockdown) = lockdown_opt.as_ref() {
                apply_to_hosted_spec(&mut spec, lockdown);
            } else if !params.approved_here {
                let notes = crate::recall::workspace::kept_by_misty(engine_kind.id(), &folder)
                    .filter(|notes| crate::engine::memory_folder::make(notes).is_ok());
                if let Some(notes) = notes {
                    if spec.resume.is_none() && !params.prompt.trim_start().starts_with('/') {
                        notes_text = Some(crate::engine::memory_folder::start(&notes));
                    }
                    spec.extra_dirs.push(notes.clone());
                    spec.writable.push(notes);
                }
            }
            let spec_json =
                serde_json::to_string(&spec).map_err(|err| ("failed", err.to_string()))?;
            self.engines
                .open(
                    params.owner_client,
                    crate::host::runs::engines::OpenRequest {
                        session: session.clone(),
                        run_id: run_id.clone(),
                        account: params.sender.clone(),
                        spec: spec_json,
                        wake: false,
                    },
                )
                .map_err(|err| ("failed", err.to_string()))?;
        }

        // 6. Build valid crate::engine::harness::TurnInput (combining optional seed/history prefix
        // without altering the raw `params.prompt` stored in the idempotency ledger).
        let effective_text = match params.prompt_prefix.as_deref().filter(|p| !p.is_empty()) {
            Some(prefix) => format!("{prefix}{}", params.prompt),
            None => params.prompt.clone(),
        };
        let effective_text = match notes_text {
            Some(notes) => format!("{notes}\n\n{effective_text}"),
            None => effective_text,
        };
        let turn_input = crate::engine::harness::TurnInput {
            turn: crate::engine::TurnId::from(run_id.as_str()),
            text: effective_text,
            attachments: params.attachments,
            sender: params.sender.clone(),
            intent: crate::engine::items::InputIntent::TurnStart,
        };
        let input_json =
            serde_json::to_string(&turn_input).map_err(|err| ("failed", err.to_string()))?;

        // 7. Persist idempotency ledger entry BEFORE dispatching engines.send().
        {
            let mut ledger = lock(&self.request_ledger);
            if let Some(existing) = ledger.get(&ledger_key) {
                if existing.session == session && existing.prompt == params.prompt {
                    return Ok(RemoteTurnStartResult::Replayed(existing.clone()));
                }
                return Err((
                    "request_conflict",
                    format!(
                        "Request `{ledger_key}` already exists with a different session or prompt."
                    ),
                ));
            }
            if ledger.len() >= MAX_LEDGER_ENTRIES {
                if let Some(oldest_key) = ledger
                    .iter()
                    .min_by_key(|(_, entry)| entry.created_at_ms)
                    .map(|(key, _)| key.clone())
                {
                    ledger.remove(&oldest_key);
                }
            }
            ledger.insert(
                ledger_key.clone(),
                RequestLedgerEntry {
                    request_id: ledger_key.clone(),
                    session: session.clone(),
                    run_id: run_id.clone(),
                    prompt: params.prompt.clone(),
                    outcome: None,
                    created_at_ms: now_ms(),
                },
            );
            self.save_ledger_locked(&ledger);
        }
        if let Some(journal) = self.runs.journal().get(&run_id) {
            journal.set_request_id(ledger_key.clone());
        }

        let client_msg_id = if params.client_message_id.trim().is_empty() {
            ledger_key.clone()
        } else {
            params.client_message_id.trim().to_owned()
        };
        let fut = match self.engines.send(
            &session,
            run_id.clone(),
            &input_json,
            client_msg_id,
            initial_bot_skills,
        ) {
            Ok(fut) => fut,
            Err(err) => {
                self.rollback_remote_turn_ledger(&ledger_key);
                return Err(("failed", err.to_string()));
            }
        };

        Ok(RemoteTurnStartResult::Dispatched {
            session,
            run_id,
            request_id: ledger_key,
            fut,
        })
    }

    pub(crate) fn answer_remote_turn(
        &self,
        session: &str,
        ask_id: String,
        raw_answer: &Value,
        sender: String,
    ) -> Result<
        futures_util::future::BoxFuture<'static, Result<Reply, misty_core::protocol::HostError>>,
        (&'static str, String),
    > {
        let session = session.trim();
        if session.is_empty() {
            return Err(("invalid", "Missing session.".into()));
        }
        if ask_id.trim().is_empty() {
            return Err(("invalid", "Missing request_id.".into()));
        }
        let normalized =
            super::normalize_request_answer(raw_answer).map_err(|msg| ("invalid", msg))?;
        let answer_json =
            serde_json::to_string(&normalized).map_err(|err| ("invalid", err.to_string()))?;
        let key = (session.to_owned(), ask_id.clone());
        {
            let mut answered = lock(&self.answered_asks);
            // The agent's program refuses a second answer too. This only says it better.
            if answered.len() >= MOST_ANSWERED {
                answered.clear();
            }
            if answered.contains(&key) {
                return Err((
                    "already_answered",
                    format!("Approval `{ask_id}` for session `{session}` was already answered."),
                ));
            }
            answered.insert(key.clone());
        }
        match self.engines.answer(session, ask_id, &answer_json, sender) {
            Ok(fut) => Ok(fut),
            Err(err) => {
                lock(&self.answered_asks).remove(&key);
                Err(match err {
                    misty_core::protocol::HostError::NotFound(_) => (
                        "not_found",
                        "That agent isn\u{2019}t running anymore.".into(),
                    ),
                    err => ("failed", err.to_string()),
                })
            }
        }
    }
}

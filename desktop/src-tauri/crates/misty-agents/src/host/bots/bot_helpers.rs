//! What agents are asked to do when a chat or a Bot starts them (`agents.list` and `agents.start`): the tasks, the folder
//! of each, and what the owner has to say yes to first. They are started as tickets of the queue (`threads`).

use crate::engine::bot_lockdown::helper_run;
use crate::engine::EngineKind;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::remote::remote_control::{computer_name, lock, RemoteControl};
use crate::host::runs::wakes::WakeSources;
pub(crate) use misty_core::text::clip;

#[path = "agent_comms_host.rs"]
pub(crate) mod comms_host;

const PER_CALL: usize = 6;
const TASK_CHARS: usize = 4_000;
const TITLE_CHARS: usize = 60;

fn agent_strength(id: &str) -> &'static str {
    match id {
        "claude" => "Strong at multi-file edits, careful reasoning, debugging, and writing tests.",
        "codex" => "Fast at focused code changes, refactors, shell checks, and repository search.",
        "gemini" => "Good at broad codebase reading, synthesis, and large-context analysis.",
        "grok" => "Good at quick iteration and concise technical answers.",
        _ => "General-purpose coding agent.",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HelperTask {
    pub(crate) engine: EngineKind,
    pub(crate) title: String,
    pub(crate) task: String,
    pub(crate) project_id: Option<String>,
    pub(crate) target_folder: Option<String>,
    pub(crate) target_host_id: Option<String>,
}

/// One planned agent start with its resolved folder, whether that folder is outside the current
/// chat's bound folder, and optional target host ID.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HelperPlanEntry {
    pub(crate) task: HelperTask,
    pub(crate) folder: PathBuf,
    pub(crate) outside_folder: bool,
    pub(crate) target_host_id: Option<String>,
}

/// What the owner is asked to approve, checked before they are asked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HelperPlan {
    pub(crate) entries: Vec<HelperPlanEntry>,
    nested_spawn: bool,
}

impl HelperPlan {
    pub(crate) fn folder_name(path: &Path) -> String {
        path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub(crate) fn outside_folder_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for entry in &self.entries {
            if entry.outside_folder {
                let shown = entry.folder.to_string_lossy().into_owned();
                if !names.contains(&shown) {
                    names.push(shown);
                }
            }
        }
        names
    }

    pub(crate) fn remote_host_ids(&self) -> Vec<String> {
        let mut hosts = Vec::new();
        for entry in &self.entries {
            if let Some(host) = entry.target_host_id.as_deref() {
                if !hosts.iter().any(|existing| existing == host) {
                    hosts.push(host.to_owned());
                }
            }
        }
        hosts
    }

    /// Returns a human-readable approval reason whenever starting this plan MUST ask the owner
    /// (folder outside the current chat's folder, remote computer target, or nested worker spawn).
    pub(crate) fn requires_owner_confirmation(&self) -> Option<String> {
        let mut reasons = Vec::new();
        if let Some(extra) = comms_host::format_plan_extra_confirmation(self) {
            reasons.push(extra);
        }
        if self.nested_spawn {
            reasons.push("A nested worker is asking to start child agents.".to_owned());
        }
        if reasons.is_empty() {
            None
        } else {
            Some(reasons.join(" "))
        }
    }

    pub(crate) fn question(&self) -> String {
        let mut unique_names: Vec<String> = Vec::new();
        for entry in &self.entries {
            let name = Self::folder_name(&entry.folder);
            if !unique_names.contains(&name) {
                unique_names.push(name);
            }
        }
        let place = if unique_names.len() == 1 {
            format!("“{}”", unique_names[0])
        } else {
            unique_names
                .iter()
                .map(|n| format!("“{n}”"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (agents, they) = match self.entries.len() {
            1 => ("1 agent".to_owned(), "It"),
            many => (format!("{many} agents"), "They"),
        };
        let mut prompt = format!(
            "Start {agents} in {place}? {they} will run as ordinary Work chats you can open and keep going after the Bot's reply."
        );
        if let Some(extra) = self.requires_owner_confirmation() {
            prompt.push(' ');
            prompt.push_str(&extra);
        }
        prompt
    }

    /// The exact tasks, one line for each agent (naming its folder and any remote computer).
    pub(crate) fn details(&self) -> Value {
        let mut details = Map::new();
        for entry in &self.entries {
            let name = entry.task.engine.display_name();
            let place = if let Some(host) = entry.target_host_id.as_deref() {
                format!("{} on {host}", Self::folder_name(&entry.folder))
            } else if entry.outside_folder {
                format!("{} — outside folder", entry.folder.to_string_lossy())
            } else {
                Self::folder_name(&entry.folder)
            };
            let mut label = format!("{name} ({place})");
            let mut number = 2;
            while details.contains_key(&label) {
                label = format!("{name} {number} ({place})");
                number += 1;
            }
            details.insert(label, json!(entry.task.task));
        }
        Value::Object(details)
    }
}

/// Whether Misty holds an agent of this kind in a sandbox.
pub(crate) fn is_held(engine: EngineKind) -> bool {
    helper_run(engine).is_some()
}

/// Antigravity holds itself, and only with Full access. So only the person's own chat with Full access starts it, and it
/// gets no more than that chat has.
fn may_start_unheld(config: &HostMcpRun, engine: EngineKind) -> bool {
    engine == EngineKind::AGY
        && cfg!(target_os = "macos")
        && config.caller == crate::tools::CallerKind::OrdinaryChat
        && config.card.helper_of.is_empty()
        && config.depth == 0
        && config.mode == crate::tools::PermissionMode::Bypass
}

/// Why an agent of this kind can't be started from here.
fn cant_start(config: &HostMcpRun, engine: EngineKind) -> Option<String> {
    if is_held(engine) || may_start_unheld(config, engine) {
        return None;
    }
    let name = engine.display_name();
    Some(if config.caller == crate::tools::CallerKind::Bot {
        format!("{name} has no sandbox Misty can use here, so a Bot can't start it.")
    } else if engine == EngineKind::AGY && cfg!(target_os = "macos") {
        format!("{name} runs in a sandbox only with Full access, so only a chat with Full access can start it.")
    } else {
        format!("{name} has no sandbox Misty can use here, so another agent can't start it.")
    })
}

/// Reads the tasks. Each task may carry its own `projectId`, `targetFolder`, and `targetHostId`.
fn parse_tasks(config: &HostMcpRun, args: &Value) -> Result<Vec<HelperTask>, String> {
    let given = args["tasks"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if given.is_empty() || given.len() > PER_CALL {
        return Err(format!("Give 1 to {PER_CALL} tasks."));
    }
    given
        .iter()
        .enumerate()
        .map(|(index, raw)| {
            let number = index + 1;
            let agent = raw["agent"].as_str().unwrap_or("").trim().to_lowercase();
            let engine = EngineKind::from_id(&agent)
                .ok_or_else(|| format!("Task {number} names an unknown agent \"{agent}\"."))?;
            if let Some(why) = cant_start(config, engine) {
                return Err(why);
            }
            let task = raw["task"].as_str().unwrap_or("").trim();
            if task.is_empty() || task.chars().count() > TASK_CHARS {
                return Err(format!(
                    "Task {number} needs instructions of up to {TASK_CHARS} characters."
                ));
            }
            let title = raw["title"]
                .as_str()
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| task.lines().next().unwrap_or(task));
            let project_id = raw["projectId"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let target_folder = raw
                .get("targetFolder")
                .or_else(|| raw.get("target_folder"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let target_host_id = raw
                .get("targetHostId")
                .or_else(|| raw.get("target_host_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_ascii_lowercase());
            Ok(HelperTask {
                engine,
                title: clip(title, TITLE_CHARS),
                task: task.to_owned(),
                project_id,
                target_folder,
                target_host_id,
            })
        })
        .collect()
}

impl RemoteControl {
    /// Lists installed coding agents on this computer with a plain description of what each
    /// is good at.
    pub(crate) fn agents_here(&self, config: &HostMcpRun) -> Value {
        let probed = self.providers.probe(&computer_name(), false);
        let available: Vec<Value> = probed
            .into_iter()
            .filter(|p| p.installed)
            .filter_map(|p| {
                let kind = EngineKind::from_id(&p.id)?;
                Some(json!({
                    "id": p.id,
                    "name": kind.display_name(),
                    "good_for": agent_strength(&p.id),
                    "sandboxed": is_held(kind),
                    "can_start": cant_start(config, kind).is_none(),
                    "signed_in": !matches!(
                        p.auth_state,
                        misty_core::protocol::AuthState::SignedOut | misty_core::protocol::AuthState::Expired
                    ),
                }))
            })
            .collect();
        json!({ "available": available })
    }

    /// Resolves the folder for a task. If omitted: uses the job's cloned project when one exists,
    /// otherwise auto-picks when exactly one allowed project fits (stating where it starts),
    /// and asks which project to use when more than one fits!
    fn resolve_agent_folder(
        &self,
        config: &HostMcpRun,
        asked: Option<&str>,
    ) -> Result<PathBuf, String> {
        if config.caller == crate::tools::CallerKind::OrdinaryChat {
            let granted: Vec<PathBuf> = config
                .card
                .allowed_projects
                .iter()
                .filter(|project| Path::new(project.as_str()).is_absolute())
                .filter_map(|project| std::fs::canonicalize(project).ok())
                .filter(|folder| folder.is_dir())
                .collect();
            if let Some(asked) = asked.map(str::trim).filter(|s| !s.is_empty()) {
                let named = |folder: &PathBuf| {
                    folder.as_path() == Path::new(asked)
                        || folder.file_name().is_some_and(|name| name == asked)
                        || std::fs::canonicalize(asked).is_ok_and(|real| real == *folder)
                };
                return granted.into_iter().find(named).ok_or_else(|| {
                    format!("“{asked}” isn't a folder this chat may start agents in.")
                });
            }
            return match granted.as_slice() {
                [] => Err("This chat has no working folder bound to start agents in.".to_owned()),
                [only] => Ok(only.clone()),
                many => {
                    let choices: Vec<String> = many
                        .iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    Err(format!(
                        "More than one folder fits ({}). Pass `projectId` on each task.",
                        choices.join(", ")
                    ))
                }
            };
        }

        let folders = &self.project_bridge.folders;
        let linked = folders.workspaces();
        let on_card: Vec<PathBuf> = config
            .card
            .allowed_projects
            .iter()
            .filter(|project| Path::new(project.as_str()).is_absolute())
            .filter_map(|project| folders.open(Path::new(project)).ok())
            .filter(|folder| linked.iter().any(|root| folder.starts_with(root)))
            .collect();

        if let Some(asked) = asked.map(str::trim).filter(|s| !s.is_empty()) {
            let named = |folder: &PathBuf| {
                folder.as_path() == Path::new(asked)
                    || folder.file_name().is_some_and(|name| name == asked)
                    || folders
                        .open(Path::new(asked))
                        .is_ok_and(|real| real == *folder)
            };
            return on_card
                .into_iter()
                .find(named)
                .ok_or_else(|| format!("“{asked}” isn't a project this Bot may start agents in."));
        }

        // Default to the project already cloned for this job if present.
        if let Some(job) = config.active_job.as_ref() {
            let cloned = lock(job).clone_project_id.clone();
            if let Some(ref cid) = cloned {
                if let Some(found) = on_card.iter().find(|f| {
                    f.as_path() == Path::new(cid)
                        || folders.open(Path::new(cid)).is_ok_and(|r| r == **f)
                }) {
                    return Ok(found.clone());
                }
            }
        }

        match on_card.as_slice() {
            [] => Err(
                "This Bot has no project folder it may start agents in. The owner can add one to the Bot's card, and it has to be a folder that is open in Misty on this computer."
                    .to_owned(),
            ),
            [only] => Ok(only.clone()),
            many => {
                let choices: Vec<String> = many
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
                Err(format!(
                    "More than one project fits ({}). Pass `projectId` on each task or ask the owner which project to start the agent in.",
                    choices.join(", ")
                ))
            }
        }
    }

    pub(crate) fn plan_agents(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<HelperPlan, String> {
        let tasks = parse_tasks(config, args)?;
        let max_depth = crate::host::bots::bot_exchanges::MAX_DELEGATION_DEPTH;
        let is_nested = config.depth > 0;
        if config.depth >= max_depth || (is_nested && max_depth <= 1) {
            return Err(format!(
                "Worker nesting depth limit ({max_depth}) reached. Finish this part yourself."
            ));
        }
        let fallback_folder = args
            .get("targetFolder")
            .or_else(|| args.get("target_folder"))
            .or_else(|| args.get("folder"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let fallback_host = args
            .get("targetHostId")
            .or_else(|| args.get("target_host_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase());
        let own_host = self.own_device_id().to_ascii_lowercase();
        let mut entries = Vec::with_capacity(tasks.len());
        for task in tasks {
            let asked_folder = task
                .target_folder
                .as_deref()
                .or(task.project_id.as_deref())
                .or(fallback_folder);
            let target_host = task
                .target_host_id
                .clone()
                .or_else(|| fallback_host.clone())
                .filter(|host| own_host.is_empty() || *host != own_host);
            let (folder, outside_folder) = if target_host.is_some() {
                // Remote host validates its own folder when it receives the spawn; show requested label to owner.
                let display = PathBuf::from(asked_folder.unwrap_or("remote-project"));
                (display, false)
            } else {
                let resolved = self.resolve_target_folder_for_spawn(config, asked_folder)?;
                (resolved.path, resolved.outside_current_folder)
            };
            entries.push(HelperPlanEntry {
                task,
                folder,
                outside_folder,
                target_host_id: target_host,
            });
        }
        Ok(HelperPlan {
            entries,
            nested_spawn: is_nested,
        })
    }

    /// Asks another computer of the same person to run a task. None when it is this computer after all.
    pub(crate) async fn send_task_to_host(
        &self,
        config: &HostMcpRun,
        task: &HelperTask,
        host: &str,
    ) -> Result<Option<Value>, String> {
        match self.verify_spawn_target_host(Some(host)).await? {
            comms_host::TargetHostCheck::Local => Ok(None),
            comms_host::TargetHostCheck::RemoteOnline { device_id, name } => self
                .spawn_agent_on_remote_host(config, task, &device_id, &name)
                .await
                .map(Some),
        }
    }

    /// Everything a run has read so far.
    pub(crate) fn sources_of(&self, config: &HostMcpRun) -> WakeSources {
        self.mcp_server
            .taint_of_run(&config.run_token, &config.job_id)
            .or_else(|| {
                config
                    .active_job
                    .as_ref()
                    .map(|job| lock(job).taint.clone())
            })
            .map(|taint| WakeSources::from_taint(&taint))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::{CallerKind, PermissionMode};

    fn chat(mode: PermissionMode) -> HostMcpRun {
        HostMcpRun {
            mode,
            ..crate::host::threads::tests::agent_in("one")
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn antigravity_is_started_only_by_a_chat_with_full_access() {
        let full = chat(PermissionMode::Bypass);
        let bot = HostMcpRun {
            caller: CallerKind::Bot,
            ..full.clone()
        };
        let mut helper_of_a_bot = full.clone();
        helper_of_a_bot.card.helper_of = "bot-1".to_owned();
        let helper = HostMcpRun {
            depth: 1,
            ..full.clone()
        };
        let asked = json!({ "tasks": [{ "agent": "agy", "task": "Do it" }] });
        assert!(parse_tasks(&full, &asked).is_ok());
        for (who, no) in [
            (chat(PermissionMode::Ask), "Full access"),
            (chat(PermissionMode::ApprovedAhead), "Full access"),
            (helper_of_a_bot, "Full access"),
            (helper, "Full access"),
            (bot, "a Bot can't"),
        ] {
            let why = parse_tasks(&who, &asked).err().unwrap();
            assert!(why.contains(no), "{why}");
        }
    }

    fn plan(tasks: Value) -> Result<HelperPlan, String> {
        let parsed = parse_tasks(&chat(PermissionMode::Ask), &json!({ "tasks": tasks }))?;
        Ok(HelperPlan {
            entries: parsed
                .into_iter()
                .map(|t| HelperPlanEntry {
                    target_host_id: t.target_host_id.clone(),
                    task: t,
                    folder: PathBuf::from("/work/shop"),
                    outside_folder: false,
                })
                .collect(),
            nested_spawn: false,
        })
    }

    #[test]
    fn the_owner_sees_every_task_before_an_agent_starts() {
        let plan = plan(json!([
            { "agent": "claude", "title": "Cart", "task": "Fix the cart total." },
            { "agent": "codex", "task": "Fix the card check.\nMore words." },
            { "agent": "claude", "task": "Fix the menu." },
        ]))
        .unwrap();
        assert!(plan.question().starts_with("Start 3 agents in “shop”?"));
        let details = plan.details();
        assert_eq!(details["Claude Code (shop)"], "Fix the cart total.");
        assert_eq!(details["Claude Code 2 (shop)"], "Fix the menu.");
        assert_eq!(details["Codex (shop)"], "Fix the card check.\nMore words.");
        assert_eq!(plan.entries[1].task.title, "Fix the card check.");
    }

    #[test]
    fn bad_tasks_are_refused_before_the_owner_is_asked() {
        assert!(plan(json!([])).is_err());
        assert!(plan(json!([{ "agent": "claude", "task": " " }])).is_err());
        assert!(plan(json!([{ "agent": "nobody", "task": "Do it" }])).is_err());
        // Misty has no sandbox to hold these in.
        assert!(plan(json!([{ "agent": "hermes", "task": "Do it" }])).is_err());
        assert!(plan(json!([{ "agent": "gemini", "task": "Do it" }])).is_err());
        let one = json!({ "agent": "claude", "task": "Do it" });
        assert!(plan(json!([one, one, one, one, one, one, one])).is_err());
    }
}

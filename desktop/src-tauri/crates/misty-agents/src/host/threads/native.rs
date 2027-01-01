//! Starts each agent program in its own way: the real program, with the person's own settings and sign-in, in the real
//! folder, going on with its own session. Misty writes nothing into the program's settings or sessions. What it adds
//! goes in as start options, for this session only.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::ticket::{Prepared, Ticket};
use crate::engine::harness::{RuntimePolicy, Selection};
use crate::engine::hosted::HostedSpec;
use crate::engine::modes::MistyMode;
use crate::engine::{EngineKind, ThreadId};
use crate::host::command;
use crate::host::runs::run_table::{THEIR_SHELL_FILE_ENV, TOOLS_ENV};
use crate::starts::run_prompt::{system_text, BROWSER_NOTE};

/// How a program's sessions say that Misty started them, so the program lists them like its own.
fn label(engine: EngineKind) -> Option<(&'static str, &'static str)> {
    match engine {
        EngineKind::Claude => Some(("CLAUDE_CODE_ENTRYPOINT", "misty")),
        // Codex and the others get Misty's name when the connection opens.
        _ => None,
    }
}

/// Buddy's chats stay in Misty. Without the label Claude Code names the session after the way it was started
/// (`sdk-cli`), and Claude's own app leaves those out of its list.
pub(crate) fn add_label(spec: &mut HostedSpec, buddy: bool) {
    if let Some((name, value)) = label(spec.engine) {
        spec.env.retain(|(known, _)| known != name);
        if !buddy {
            spec.env.push((name.to_owned(), value.to_owned()));
        }
    }
}

fn mode_of(ticket: &Ticket) -> MistyMode {
    if ticket.setup.run.planning {
        return MistyMode::Plan;
    }
    match crate::host::bots::bot_card::parse_permission_mode(&ticket.setup.run.mode) {
        crate::tools::PermissionMode::Bypass => MistyMode::FullAccess,
        crate::tools::PermissionMode::ApprovedAhead => MistyMode::AcceptEdits,
        crate::tools::PermissionMode::Ask => MistyMode::Supervised,
    }
}

fn filled(text: &str) -> Option<String> {
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// Starts a ticket that no window asked for, such as an agent that another one started.
pub(crate) fn prepare(ticket: &Ticket, binary: Option<PathBuf>) -> Result<Prepared, String> {
    let engine = EngineKind::from_id(&ticket.engine)
        .ok_or_else(|| format!("Misty can't run {} yet.", ticket.engine))?;
    let folder = PathBuf::from(&ticket.folder);
    if ticket.folder.trim().is_empty() || !folder.is_dir() {
        return Err("This thread's folder is no longer on this computer.".to_owned());
    }
    let binary = binary
        .or_else(|| crate::host::runs::provider_probe::find_in_path(engine.binary_name()))
        .ok_or_else(|| {
            format!(
                "{} isn't installed on this computer.",
                engine.display_name()
            )
        })?;
    let (mode, args) = if ticket.setup.locked {
        crate::engine::bot_lockdown::helper_run(engine).ok_or_else(|| {
            format!(
                "{} has no sandbox Misty can use here.",
                engine.display_name()
            )
        })?
    } else {
        (mode_of(ticket), Vec::new())
    };
    if let Some(does) = engine
        .does_unasked()
        .filter(|_| mode != MistyMode::FullAccess)
    {
        return Err(format!(
            "{} {does} without asking, so it can start by itself only with Full access.",
            engine.display_name()
        ));
    }
    let run = &ticket.setup.run;
    let mut env = crate::engine::run_env::usual_run_env();
    for (name, value) in &ticket.setup.env {
        env.retain(|(known, _)| known != name);
        env.push((name.clone(), value.clone()));
    }
    let mut spec = HostedSpec {
        engine,
        thread: ThreadId::from(ticket.thread.as_str()),
        folder: folder.clone(),
        extra_dirs: Vec::new(),
        binary,
        env,
        resume: None,
        selection: Selection::new(filled(&run.model), filled(&run.effort), None),
        policy: RuntimePolicy::of(mode, true),
        mcp: Value::Null,
        system: filled(&run.instructions),
        budget_usd: None,
        args,
        reported_modes: Vec::new(),
        thread_config: json!({ "same_owner_control": true }),
        writable: vec![folder.clone()],
        observe: Vec::new(),
        caps: ticket.setup.caps,
        interrupt_timeout_ms: None,
    };
    let mut first = String::new();
    if !ticket.setup.locked {
        if let Some(notes) = notes_of(&ticket.engine, &folder) {
            first = crate::engine::memory_folder::start(&notes);
            spec.extra_dirs.push(notes.clone());
            spec.writable.push(notes);
        }
    }
    Ok(Prepared {
        fingerprint: format!(
            "{}",
            json!({
                "engine": ticket.engine, "folder": ticket.folder, "model": run.model, "effort": run.effort,
                "mode": run.mode, "planning": run.planning, "system": run.instructions, "env": ticket.setup.env,
            })
        ),
        spec,
        text: ticket.work.text.clone(),
        attachments: ticket.work.attachments.clone(),
        skills: Vec::new(),
        run: run.clone(),
        read: crate::tools::TaintState::default(),
        first,
        history: String::new(),
        fresh: false,
        resume: None,
        rollback_before_turn: None,
        after_limit: ticket.setup.after_limit.clone(),
        staged: super::ticket::Staged::default(),
        meanwhile: Vec::new(),
        shared: None,
        card: None,
    })
}

/// The agent's own notes for a project, for the programs that don't keep any themselves.
pub(super) fn notes_of(engine: &str, folder: &Path) -> Option<PathBuf> {
    crate::recall::workspace::kept_by_misty(engine, folder)
        .filter(|notes| crate::engine::memory_folder::make(notes).is_ok())
}

/// Whether this agent types `misty` in its own shell. Only with Full access, where commands run without a question, and
/// only programs whose shell can reach Misty. Every other one gives the same commands to a tool called `misty`.
pub(crate) fn uses_command(spec: &HostedSpec, ticket: &Ticket) -> bool {
    matches!(spec.engine, EngineKind::Claude | EngineKind::PI)
        && spec.policy.mode() == MistyMode::FullAccess
        && !ticket.setup.locked
        && !ticket.is_buddys()
}

/// Gives the agent the `misty` command and its guide, for this session only.
pub(crate) fn add_command(spec: &mut HostedSpec, tools: &str, shell_file: Option<PathBuf>) {
    spec.env.push((TOOLS_ENV.to_owned(), tools.to_owned()));
    if let Some(file) = shell_file.filter(|_| spec.engine == EngineKind::Claude) {
        const ENV_FILE: &str = "CLAUDE_ENV_FILE";
        let theirs = spec.env.iter().position(|(name, _)| name == ENV_FILE);
        if let Some(at) = theirs {
            let (_, theirs) = spec.env.remove(at);
            spec.env.push((THEIR_SHELL_FILE_ENV.to_owned(), theirs));
        }
        let file = file.to_string_lossy().into_owned();
        spec.env.push((ENV_FILE.to_owned(), file));
    }
    spec.system = system_text([told_in_commands(spec), Some(command::GUIDE.to_owned())]);
}

/// What the agent is told for the chat, with Misty's tools named as the commands they are.
fn told_in_commands(spec: &mut HostedSpec) -> Option<String> {
    let told = spec.system.take()?;
    Some(command::in_our_words(&told.replace(BROWSER_NOTE, "")))
}

/// Adds the tool called `misty` beside the person's own servers, for this session only. It says itself what it takes.
pub(crate) fn add_tools(spec: &mut HostedSpec, misty: Value) {
    spec.system = told_in_commands(spec).filter(|told| !told.trim().is_empty());
    let Value::Object(misty) = misty else {
        return;
    };
    if !spec.mcp.is_object() {
        spec.mcp = json!({});
    }
    if let Some(servers) = spec.mcp.as_object_mut() {
        servers.extend(misty);
    }
}

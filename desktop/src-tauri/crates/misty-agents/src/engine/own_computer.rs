//! Build chats whose commands run on a computer of their own.
//!
//! The agent's CLI and its sign-in stay on the owner's computer, so nothing the CLI could do there by itself may be
//! left on: no shell, no file tools, no internet, no hooks, and no tool server that is a program here. What the agent
//! does goes through Misty's own tools, which run commands in the chat's computer and keep to the chat's folder.
//!
//! Every agent CLI is started by `hosted::open`, which asks here first. It doesn't matter who starts the turn, whether
//! a window is open, or which permission mode the chat has.

use std::collections::HashSet;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, RwLock};

use futures_util::future::BoxFuture;
use serde_json::{json, Value};

use crate::engine::approvals::{Grant, RequestKind};
use crate::engine::bot_lockdown::{
    is_valid_extra_mcp_server, BotLockdownConfig, BUILTIN_DISALLOWED_TOOLS,
};
use crate::engine::engine::EngineKind;
use crate::engine::gate::{Gate, GateAsk, GateVerdict, SharedGate};
use crate::engine::hosted::{FrameSink, HostedSpec};
use crate::engine::transport::{CommandSpec, ProcessControl, Spawned, Spawner};

/// The CLI's own tools that touch nothing: they ask the owner something, plan, or keep a list.
const HARMLESS: &[&str] = &[
    "AskUserQuestion",
    "EnterPlanMode",
    "ExitPlanMode",
    "TodoWrite",
    "TodoRead",
    "TaskCreate",
    "TaskUpdate",
    "TaskList",
    "TaskGet",
    "ToolSearch",
    "ListMcpResourcesTool",
    "ReadMcpResourceTool",
];

/// Newer tools of the CLIs that the Bots' list doesn't name.
const ALSO_OFF: &[&str] = &[
    "BashOutput",
    "KillShell",
    "KillBash",
    "PowerShell",
    "REPL",
    "LSP",
];

/// Tools of Codex that would work on this computer, or on the internet past the chat's door.
const CODEX_OFF: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "unified_exec_tty",
    "shell_snapshot",
    "apply_patch_freeform",
    "view_image",
    "js_repl",
    "code_mode",
    "code_mode_host",
    "computer_use",
    "browser_use",
    "browser_use_external",
    "browser_use_full_cdp_access",
    "in_app_browser",
    "web_search_request",
    "hooks",
    "plugins",
    "remote_plugin",
    "apps",
    "multi_agent",
    "workspace_dependencies",
    "skill_mcp_dependency_install",
];

const MOST_PROJECT_NOTES: usize = 24 * 1024;
const GUIDE_BEGINS: &str = "# This chat has its own computer";

const GUIDE: &str = "# This chat has its own computer

Commands in this chat run in a small Linux computer of its own, never on the owner's computer. Your own shell, file and web tools are off. Use Misty's tools:

- `machine.run` runs a command there, in the same project folder. Set `background` for a server or anything long, then use `machine.processes`, `machine.output` and `machine.stop`.
- `files.*` reads and changes the project's files. Changed files go in before each command, and what a command changed comes back after it. What Git ignores, like node_modules, stays in the computer.
- `machine.preview` shows an app that listens on a port there. `screen.*` works its desktop and browser.
- There is no `.git` folder there, so Git commands don't work in it. The owner commits in Changes.
- The internet is closed except for the usual package registries and the addresses the owner allowed. When a command needs another one, Misty asks the owner; run the command again after a yes.
- `docker` works there. Nothing in it can become root.
- Apple apps don't build there: there is no xcodebuild or simctl. The owner builds and runs the app on their Mac. Use `device.*` to look at it and work it in that Mac's simulators.
- When a call says that the computer isn't ready, nothing ran. Say why, and never look for another way to run it.";

#[derive(Default)]
struct Known {
    chats: HashSet<String>,
    /// Why the list couldn't be read. Then nobody knows which chats have a computer, so no chat starts.
    unknown: Option<String>,
}

static KNOWN: LazyLock<RwLock<Known>> = LazyLock::new(RwLock::default);

/// The chats with a computer of their own, as they were written down. Said once at the start.
pub(crate) fn know(chats: Result<HashSet<String>, String>) {
    let mut known = KNOWN.write().unwrap_or_else(PoisonError::into_inner);
    match chats {
        Ok(chats) => {
            known.chats.extend(chats);
            known.unknown = None;
        }
        Err(why) => known.unknown = Some(why),
    }
}

pub(crate) fn set(conversation: &str, has_one: bool) {
    let mut known = KNOWN.write().unwrap_or_else(PoisonError::into_inner);
    if has_one {
        known.chats.insert(conversation.to_owned());
    } else {
        known.chats.remove(conversation);
    }
}

pub(crate) fn has(conversation: &str) -> bool {
    KNOWN
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .chats
        .contains(conversation)
}

/// Whether the list couldn't be read, so that any chat may be one of them.
pub(crate) fn is_unknown() -> bool {
    KNOWN
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .unknown
        .is_some()
}

/// What `hosted::open` starts for a chat with its own computer.
pub(crate) struct Held {
    pub spec: HostedSpec,
    pub spawner: Arc<dyn Spawner>,
    pub gate: SharedGate,
    control: Kept,
}

type Kept = Arc<Mutex<Option<Arc<dyn ProcessControl>>>>;

impl Held {
    /// Ends the CLI at once if it ever starts something on this computer by itself.
    pub fn watch(&self, observer: Option<FrameSink>) -> Option<FrameSink> {
        let control = Arc::clone(&self.control);
        Some(Arc::new(move |frame: &Value| {
            if let Some(kind) = works_here(frame) {
                #[cfg(feature = "daemon")]
                tracing::error!(
                    %kind,
                    "an agent whose own tools are off used one, so it was stopped"
                );
                #[cfg(not(feature = "daemon"))]
                eprintln!("an agent whose own tools are off used one ({kind}), so it was stopped");
                let kept = control
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                if let Some(kept) = kept {
                    tokio::spawn(async move { kept.kill().await });
                }
            }
            if let Some(observer) = observer.as_ref() {
                observer(frame);
            }
        }))
    }
}

fn works_here(frame: &Value) -> Option<&str> {
    if frame["method"].as_str() != Some("item/started") {
        return None;
    }
    frame["params"]["item"]["type"]
        .as_str()
        .filter(|kind| matches!(*kind, "commandExecution" | "fileChange" | "webSearch"))
}

/// The way this session has to start, when its chat has a computer of its own. Nothing for every other session.
pub(crate) fn hold(
    spec: &HostedSpec,
    spawner: &Arc<dyn Spawner>,
    gate: &SharedGate,
) -> Option<Held> {
    let chat = spec.thread.to_string();
    let unknown = KNOWN
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .unknown
        .clone();
    if let Some(why) = unknown {
        return Some(refused(
            spec,
            gate,
            format!(
                "Misty can't tell which chats have their own computer, so no agent starts: {why}"
            ),
        ));
    }
    if !has(&chat) {
        return None;
    }
    let mut held = spec.clone();
    held.mcp = without_programs(&spec.mcp);
    held.extra_dirs.clear();
    held.writable.clear();
    let ready = match spec.engine {
        EngineKind::Claude => hold_claude(&mut held),
        EngineKind::Codex => hold_codex(&mut held),
        EngineKind::Acp(_) => Err(
            "This agent can't switch off its own commands, so it can't work in a chat that has its own computer. Choose Claude Code or Codex."
                .into(),
        ),
    };
    if let Err(why) = ready {
        return Some(refused(spec, gate, why));
    }
    let control = Kept::default();
    Some(Held {
        spec: held,
        spawner: Arc::new(Watched {
            spawner: Arc::clone(spawner),
            control: Arc::clone(&control),
        }),
        gate: Arc::new(Closed {
            gate: Arc::clone(gate),
        }),
        control,
    })
}

fn refused(spec: &HostedSpec, gate: &SharedGate, why: String) -> Held {
    Held {
        spec: spec.clone(),
        spawner: Arc::new(Refuses(why)),
        gate: Arc::clone(gate),
        control: Kept::default(),
    }
}

/// Starts nothing, and says why.
struct Refuses(String);

impl Spawner for Refuses {
    fn spawn(&self, _: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let why = self.0.clone();
        Box::pin(async move { Err(io::Error::other(why)) })
    }
}

struct Watched {
    spawner: Arc<dyn Spawner>,
    control: Kept,
}

impl Spawner for Watched {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let starting = self.spawner.spawn(spec);
        let control = Arc::clone(&self.control);
        Box::pin(async move {
            let spawned = starting.await?;
            *control.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(Arc::clone(&spawned.control));
            Ok(spawned)
        })
    }
}

/// Says no to whatever the CLI wants to do on this computer itself, also in a mode that allows everything.
struct Closed {
    gate: SharedGate,
}

impl Gate for Closed {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        let ours = ask.kind == RequestKind::McpElicitation
            || ask.tool.starts_with("mcp__")
            || HARMLESS.contains(&ask.tool.as_str());
        if ours {
            return self.gate.decide(ask);
        }
        Box::pin(async {
            GateVerdict::Deny(
                "This chat has its own computer, so nothing runs on the owner's. Use Misty's machine.run for commands and files.* for files."
                    .into(),
            )
        })
    }

    fn granted(&self, grant: Grant) {
        self.gate.granted(grant);
    }
}

/// Leaves out tool servers that are programs: they would run on this computer.
fn without_programs(mcp: &Value) -> Value {
    let Some(servers) = mcp.as_object() else {
        return mcp.clone();
    };
    Value::Object(
        servers
            .iter()
            .filter(|(_, server)| server["url"].is_string() && server.get("command").is_none())
            .map(|(name, server)| (name.clone(), server.clone()))
            .collect(),
    )
}

fn lock_up(spec: &mut HostedSpec) {
    let mut config = BotLockdownConfig::for_bot("ask", PathBuf::new());
    config.chat = true;
    config.allowed_tools = HARMLESS.iter().map(|tool| (*tool).to_owned()).collect();
    config.disallowed_tools = BUILTIN_DISALLOWED_TOOLS
        .iter()
        .chain(ALSO_OFF)
        .filter(|tool| !HARMLESS.contains(tool))
        .map(|tool| (*tool).to_owned())
        .collect();
    let servers = spec
        .mcp
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, _)| name.clone())
        .filter(|name| is_valid_extra_mcp_server(name, "misty"))
        .collect();
    let config = config.with_extra_mcp_servers(servers);
    if !spec.thread_config.is_object() {
        spec.thread_config = json!({});
    }
    spec.thread_config["bot_lockdown"] = json!(config);
}

/// The words after an option, up to the next option.
fn taken(args: &mut Vec<String>, option: &str) -> Vec<String> {
    let mut found = Vec::new();
    while let Some(at) = args.iter().position(|arg| arg == option) {
        args.remove(at);
        while at < args.len() && !args[at].starts_with("--") {
            found.push(args.remove(at));
        }
    }
    let joined = format!("{option}=");
    while let Some(at) = args.iter().position(|arg| arg.starts_with(&joined)) {
        found.push(args.remove(at)[joined.len()..].to_owned());
    }
    found
}

fn hold_claude(spec: &mut HostedSpec) -> Result<(), String> {
    lock_up(spec);
    let mut args = std::mem::take(&mut spec.args);
    for option in [
        "--allowedTools",
        "--allowed-tools",
        "--tools",
        "--setting-sources",
        "--strict-mcp-config",
        "--mcp-config",
        "--add-dir",
        "--plugin-dir",
        "--agents",
        "--permission-mode",
        "--dangerously-skip-permissions",
        "--allow-dangerously-skip-permissions",
    ] {
        taken(&mut args, option);
    }
    let mut off: Vec<String> = taken(&mut args, "--disallowedTools")
        .iter()
        .flat_map(|list| list.split(','))
        .map(|tool| tool.trim().to_owned())
        .filter(|tool| !tool.is_empty())
        .collect();
    if let Some(config) = BotLockdownConfig::from_thread_config(&spec.thread_config) {
        for tool in config.disallowed_tools {
            if !off.contains(&tool) {
                off.push(tool);
            }
        }
    }
    let mut settings = json!({});
    for words in taken(&mut args, "--settings") {
        let known: Value = serde_json::from_str(&words)
            .map_err(|_| "Claude Code's settings for this chat couldn't be read.".to_owned())?;
        if let Some(known) = known.as_object() {
            for (name, value) in known {
                settings[name.as_str()] = value.clone();
            }
        }
    }
    if let Some(settings) = settings.as_object_mut() {
        // Its sandbox is for commands, and none runs. Hooks and the shell in skills would run here.
        for name in ["sandbox", "hooks", "statusLine", "apiKeyHelper"] {
            settings.remove(name);
        }
    }
    settings["disableAllHooks"] = json!(true);
    settings["disableSkillShellExecution"] = json!(true);
    settings["enableAllProjectMcpServers"] = json!(false);
    args.extend([
        "--strict-mcp-config".to_owned(),
        // Settings of the person or the project can start programs here.
        "--setting-sources".to_owned(),
        String::new(),
        "--tools".to_owned(),
        HARMLESS.join(","),
        "--disallowedTools".to_owned(),
        off.join(","),
        "--settings".to_owned(),
        settings.to_string(),
    ]);
    let guide = guide(&spec.folder, true);
    match args
        .iter()
        .position(|arg| arg == "--append-system-prompt-file")
        .and_then(|at| args.get(at + 1))
    {
        Some(file) => add_to(Path::new(file), &guide)?,
        None => add_system(spec, &guide),
    }
    spec.args = args;
    Ok(())
}

fn add_system(spec: &mut HostedSpec, guide: &str) {
    let before = spec.system.take().unwrap_or_default();
    spec.system = Some(if before.trim().is_empty() {
        guide.to_owned()
    } else {
        format!("{before}\n\n{guide}")
    });
}

/// The file was made for this start only, so nothing else reads what is added.
#[allow(
    clippy::disallowed_methods,
    reason = "adds to the private text file that Misty staged for this start"
)]
fn add_to(file: &Path, guide: &str) -> Result<(), String> {
    let failed =
        |error: io::Error| format!("What the agent has to know couldn't be written: {error}");
    let before = std::fs::read_to_string(file).map_err(failed)?;
    if before.contains(GUIDE_BEGINS) {
        return Ok(());
    }
    std::fs::write(file, format!("{before}\n\n{guide}")).map_err(failed)
}

/// What the agent has to know. Claude Code reads a project's own notes only together with its settings, which are off.
#[allow(
    clippy::disallowed_methods,
    reason = "reads the notes for agents at the top of the chat's own folder"
)]
fn guide(folder: &Path, with_notes: bool) -> String {
    let mut words = GUIDE.to_owned();
    if !with_notes {
        return words;
    }
    for name in ["AGENTS.md", "CLAUDE.md"] {
        let path = folder.join(name);
        let own = std::fs::symlink_metadata(&path).is_ok_and(|about| about.is_file());
        let Some(notes) = own
            .then(|| std::fs::read_to_string(&path).ok())
            .flatten()
            .filter(|notes| !notes.trim().is_empty())
        else {
            continue;
        };
        let mut end = notes.len().min(MOST_PROJECT_NOTES);
        while !notes.is_char_boundary(end) {
            end -= 1;
        }
        words.push_str(&format!(
            "\n\n# The project's {name}\n\n{}",
            notes[..end].trim()
        ));
        if end < notes.len() {
            words.push_str(&format!("\n\n(The rest is in {name}.)"));
        }
    }
    words
}

/// A part of `mcp_servers.<name>.<setting>` in an override, with its name.
fn server_of(setting: &str) -> Option<(&str, &str)> {
    let rest = setting.trim_start().strip_prefix("mcp_servers.")?;
    let (name, rest) = rest.split_once('.')?;
    Some((name, rest))
}

fn hold_codex(spec: &mut HostedSpec) -> Result<(), String> {
    lock_up(spec);
    let programs: HashSet<String> = spec
        .args
        .iter()
        .filter_map(|arg| server_of(arg))
        .filter(|(_, rest)| rest.starts_with("command"))
        .map(|(name, _)| name.to_owned())
        .collect();
    let mut kept_servers: HashSet<String> = spec
        .mcp
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, _)| name.clone())
        .collect();
    let mut args = Vec::with_capacity(spec.args.len());
    let mut rest = std::mem::take(&mut spec.args).into_iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-c" | "--config" => {
                let Some(setting) = rest.next() else { break };
                match server_of(&setting) {
                    Some((name, _)) if programs.contains(name) => continue,
                    Some((name, _)) => {
                        kept_servers.insert(name.to_owned());
                    }
                    None => {}
                }
                args.extend([arg, setting]);
            }
            "--enable" | "--sandbox" | "-s" | "--ask-for-approval" | "-a" | "--add-dir" => {
                rest.next();
            }
            "--dangerously-bypass-approvals-and-sandbox"
            | "--yolo"
            | "--full-auto"
            | "--search" => {}
            _ => args.push(arg),
        }
    }
    let mut last: Vec<String> = CODEX_OFF
        .iter()
        .map(|feature| format!("features.{feature}=false"))
        .collect();
    for name in own_servers(spec)? {
        if !kept_servers.contains(&name) {
            last.push(format!("mcp_servers.{name}.enabled=false"));
        }
    }
    last.push("tools.view_image=false".into());
    last.push("web_search=\"disabled\"".into());
    last.push("notify=[]".into());
    // A project Codex doesn't trust can't bring settings of its own, and settings can start programs.
    last.push(format!(
        "projects={{{}={{trust_level=\"untrusted\"}}}}",
        json!(spec.folder.to_string_lossy())
    ));
    for setting in last {
        args.extend(["-c".to_owned(), setting]);
    }
    spec.args = args;
    if let Some(config) = spec.thread_config.as_object_mut() {
        config.retain(|name, _| name != "default_permissions" && !name.starts_with("permissions."));
        for feature in CODEX_OFF {
            config.insert(format!("features.{feature}"), json!(false));
        }
        config.insert("tools.view_image".into(), json!(false));
        config.insert("web_search".into(), json!("disabled"));
    }
    let guide = guide(&spec.folder, false);
    add_system(spec, &guide);
    Ok(())
}

/// The names of the tool servers in the person's own settings for Codex. They are programs of theirs on this computer.
#[allow(
    clippy::disallowed_methods,
    reason = "reads Codex's own settings in place, wherever CODEX_HOME puts them"
)]
fn own_servers(spec: &HostedSpec) -> Result<Vec<String>, String> {
    let named = spec
        .env
        .iter()
        .find(|(name, _)| name == "CODEX_HOME")
        .map(|(_, home)| OsString::from(home))
        .or_else(|| std::env::var_os("CODEX_HOME"))
        .filter(|home| !home.is_empty());
    let home = named
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".codex")));
    let Some(home) = home else {
        return Err("Codex's settings weren't found.".into());
    };
    match std::fs::read_to_string(home.join("config.toml")) {
        Ok(words) => servers_in(&words),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("Codex's settings couldn't be read: {error}")),
    }
}

/// Finds them without understanding all of the file. What isn't understood is refused, not passed over.
fn servers_in(words: &str) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = Vec::new();
    for line in words.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if !line.contains("mcp_servers") {
            continue;
        }
        let inside = line
            .trim_start_matches('[')
            .split([']', '='])
            .next()
            .unwrap_or_default()
            .trim();
        // The bare table holds nothing by itself.
        if inside == "mcp_servers" && line.starts_with('[') {
            continue;
        }
        if !inside.starts_with("mcp_servers") {
            // A value that only mentions the word.
            continue;
        }
        let name = inside
            .strip_prefix("mcp_servers")
            .map(str::trim_start)
            .and_then(|rest| rest.strip_prefix('.'))
            .map(|rest| rest.split('.').next().unwrap_or_default().trim());
        let plain = name.filter(|name| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        });
        let Some(name) = plain else {
            return Err("Codex's settings name a tool server in a way Misty can't switch off, so Codex can't work in a chat that has its own computer.".into());
        };
        if !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_taken_out_with_their_words() {
        let mut args: Vec<String> = [
            "--allowedTools",
            "WebSearch",
            "WebFetch",
            "--fast-mode",
            "on",
            "--settings={}",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(
            taken(&mut args, "--allowedTools"),
            ["WebSearch", "WebFetch"]
        );
        assert_eq!(taken(&mut args, "--settings"), ["{}"]);
        assert_eq!(args, ["--fast-mode", "on"]);
    }

    #[test]
    fn a_tool_server_that_is_a_program_is_left_out() {
        let mcp = json!({
            "misty": { "type": "http", "url": "http://127.0.0.1:1/mcp" },
            "shell": { "command": "/bin/sh" },
        });
        let kept = without_programs(&mcp);
        assert!(kept.get("misty").is_some() && kept.get("shell").is_none());
    }

    #[test]
    fn the_persons_own_tool_servers_are_found_by_name() {
        let words = "model = \"x\"\n[mcp_servers.files]\ncommand = \"a\"\n[mcp_servers.files.env]\nA = \"1\"\n[mcp_servers.web-two]\nurl = \"https://x\"\n";
        assert_eq!(servers_in(words).unwrap(), ["files", "web-two"]);
        assert!(servers_in("mcp_servers = { a = { command = \"x\" } }").is_err());
        assert!(servers_in("[mcp_servers.\"a b\"]").is_err());
    }

    #[test]
    fn nothing_harmful_is_called_harmless() {
        for tool in [
            "Bash",
            "Read",
            "Write",
            "Edit",
            "WebFetch",
            "WebSearch",
            "Task",
            "Skill",
        ] {
            assert!(!HARMLESS.contains(&tool));
        }
    }
}

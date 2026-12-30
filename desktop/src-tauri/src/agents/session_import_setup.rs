//! Skills, instructions and MCP addresses kept by other agent tools on this computer: shown first,
//! then copied into Misty or into the agent the person picks.
//!
//! Keys never come along. The values of `env` and `headers` are skipped while the file is parsed, an
//! address loses its sign-in and query, and a server whose command or address looks like it holds a
//! key is named but can't be picked. Known secrets are blanked in instructions. Nothing that already
//! exists is replaced.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads a fixed list of the person's own agent files, which Misty's file gate doesn't open for anything else"
)]

use std::collections::{BTreeMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use misty_agents::engine::redact::{clip, redact_secrets};
use serde::de::{IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use tauri::State;

use super::record::{self, Made};
use crate::app::runtime::MistyRuntime;
use crate::config::mcp::add::{add_server, McpAddRequest, McpAddTarget};
use crate::config::mcp::engine_mcp_inventory;
use crate::engines::extension_repos::skills_import_local;

/// The agent CLIs whose own settings Misty can add to and take back from.
const TARGETS: &[(&str, &str)] = &[("claude", "Claude Code"), ("codex", "Codex")];
const MOST_CONFIG_BYTES: u64 = 24 << 20;
const MOST_INSTRUCTION_BYTES: u64 = 128 << 10;
const MOST_ITEMS: usize = 200;
const PREVIEW_CHARS: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SetupKind {
    Skill,
    Instructions,
    Mcp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SetupStatus {
    Ready,
    /// The same thing is already where it would go.
    Already,
    /// It can't come along, and `note` says why.
    Blocked,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupItem {
    pub id: String,
    pub kind: SetupKind,
    pub tool: String,
    pub name: String,
    pub description: String,
    pub status: SetupStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SetupTarget {
    pub id: &'static str,
    pub name: &'static str,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupPreview {
    pub items: Vec<SetupItem>,
    pub targets: Vec<SetupTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<&'static str>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupImportRequest {
    #[serde(default)]
    pub account: Option<String>,
    pub import_id: String,
    #[serde(default)]
    pub target: Option<String>,
    pub items: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupResult {
    pub id: String,
    pub kind: SetupKind,
    pub name: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// An item with what is needed to make it, which never leaves this module.
struct Found {
    item: SetupItem,
    source: Source,
}

enum Source {
    Skill {
        folder: PathBuf,
        slug: String,
        sha256: String,
    },
    Instructions {
        text: String,
    },
    Server(ServerTarget),
    None,
}

#[derive(Clone)]
enum ServerTarget {
    Command { command: String, args: Vec<String> },
    Address(String),
}

// ---- Where other tools keep things ----

struct Tool {
    id: &'static str,
    name: &'static str,
    skills: &'static [&'static str],
    instructions: Option<&'static str>,
    servers: Option<(ServerFile, &'static str)>,
}

#[derive(Clone, Copy)]
enum ServerFile {
    /// `{"mcpServers": {…}}`
    McpServers,
    /// `{"servers": {…}}`
    Servers,
    /// `{"mcp": {…}}`
    Mcp,
    /// `[mcp_servers.name]`
    Toml,
}

#[cfg(target_os = "macos")]
const CLAUDE_DESKTOP: &str = "Library/Application Support/Claude/claude_desktop_config.json";
#[cfg(windows)]
const CLAUDE_DESKTOP: &str = "AppData/Roaming/Claude/claude_desktop_config.json";
#[cfg(not(any(target_os = "macos", windows)))]
const CLAUDE_DESKTOP: &str = ".config/Claude/claude_desktop_config.json";

#[cfg(target_os = "macos")]
const VS_CODE: &str = "Library/Application Support/Code/User/mcp.json";
#[cfg(windows)]
const VS_CODE: &str = "AppData/Roaming/Code/User/mcp.json";
#[cfg(not(any(target_os = "macos", windows)))]
const VS_CODE: &str = ".config/Code/User/mcp.json";

const TOOLS: &[Tool] = &[
    Tool {
        id: "claude",
        name: "Claude Code",
        skills: &[".claude/skills"],
        instructions: Some(".claude/CLAUDE.md"),
        servers: Some((ServerFile::McpServers, ".claude.json")),
    },
    Tool {
        id: "codex",
        name: "Codex",
        skills: &[".codex/skills"],
        instructions: Some(".codex/AGENTS.md"),
        servers: Some((ServerFile::Toml, ".codex/config.toml")),
    },
    Tool {
        id: "cursor",
        name: "Cursor",
        skills: &[".cursor/skills"],
        instructions: None,
        servers: Some((ServerFile::McpServers, ".cursor/mcp.json")),
    },
    Tool {
        id: "gemini",
        name: "Gemini CLI",
        skills: &[".gemini/skills"],
        instructions: Some(".gemini/GEMINI.md"),
        servers: Some((ServerFile::McpServers, ".gemini/settings.json")),
    },
    Tool {
        id: "agy",
        name: "Antigravity",
        skills: &[".gemini/antigravity/skills", ".gemini/config/skills"],
        instructions: None,
        servers: Some((ServerFile::McpServers, ".gemini/config/mcp_config.json")),
    },
    Tool {
        id: "grok",
        name: "Grok",
        skills: &[".grok/skills"],
        instructions: Some(".grok/AGENTS.md"),
        servers: Some((ServerFile::Toml, ".grok/config.toml")),
    },
    Tool {
        id: "opencode",
        name: "OpenCode",
        skills: &[".config/opencode/skills"],
        instructions: Some(".config/opencode/AGENTS.md"),
        servers: Some((ServerFile::Mcp, ".config/opencode/opencode.json")),
    },
    Tool {
        id: "windsurf",
        name: "Windsurf",
        skills: &[".codeium/windsurf/skills"],
        instructions: Some(".codeium/windsurf/memories/global_rules.md"),
        servers: Some((ServerFile::McpServers, ".codeium/windsurf/mcp_config.json")),
    },
    Tool {
        id: "vscode",
        name: "VS Code",
        skills: &[],
        instructions: None,
        servers: Some((ServerFile::Servers, VS_CODE)),
    },
    Tool {
        id: "claude-desktop",
        name: "Claude Desktop",
        skills: &[],
        instructions: None,
        servers: Some((ServerFile::McpServers, CLAUDE_DESKTOP)),
    },
    Tool {
        id: "agents",
        name: "Shared agent folder",
        skills: &[".agents/skills"],
        instructions: None,
        servers: None,
    },
];

/// The two CLIs Misty adds to can be told to keep their files somewhere else.
fn located(tool: &Tool, relative: &str, home: &Path) -> PathBuf {
    let moved = match tool.id {
        "claude" => relative
            .strip_prefix(".claude/")
            .map(|rest| crate::config::support::claude_home().join(rest)),
        "codex" => relative
            .strip_prefix(".codex/")
            .map(|rest| crate::config::support::codex_home().join(rest)),
        _ => None,
    };
    moved.unwrap_or_else(|| home.join(relative))
}

pub(super) fn instructions_file(target: &str) -> Option<PathBuf> {
    match target {
        "claude" => Some(crate::config::support::claude_home().join("CLAUDE.md")),
        "codex" => Some(crate::config::support::codex_home().join("AGENTS.md")),
        _ => None,
    }
}

/// A file's text, or nothing when there is no such file. A file over the limit is refused, not cut.
pub(super) fn read_text(path: &Path, most: u64) -> Result<Option<String>, String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("couldn't be opened".into()),
    };
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return Ok(None);
    }
    let mut text = String::new();
    file.take(most + 1)
        .read_to_string(&mut text)
        .map_err(|_| "couldn't be read")?;
    if text.len() as u64 > most {
        return Err("is too large".into());
    }
    Ok(Some(text))
}

// ---- Keys ----

/// Whether a word is long and random enough to be a key rather than a name. Names are made of short
/// words joined by hyphens, so a hyphenated one has to mix cases and digits as well.
fn looks_random(word: &str) -> bool {
    let has = |part: &str, test: fn(&char) -> bool| part.chars().any(|c| test(&c));
    let mixed = has(word, char::is_ascii_digit)
        && has(word, char::is_ascii_uppercase)
        && has(word, char::is_ascii_lowercase);
    (word.len() >= 32 && mixed)
        || uuid::Uuid::parse_str(word).is_ok()
        || word.split(['-', '_']).any(|part| {
            part.len() >= 16
                && has(part, char::is_ascii_digit)
                && has(part, char::is_ascii_alphabetic)
        })
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

/// Errs on the side of yes: a server that is wrongly left out can be added by hand, and a key that
/// was copied can't be taken back.
fn holds_key(text: &str) -> bool {
    if redact_secrets(text) != text {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    if [
        "api-key",
        "api_key",
        "apikey",
        "token",
        "secret",
        "password",
        "passwd",
        "bearer",
        "authorization",
        "credential",
    ]
    .iter()
    .any(|word| lower.contains(word))
    {
        return true;
    }
    // `NAME=value` handed to a command is a variable, and those are where keys are kept.
    let variable = text.split_once('=').is_some_and(|(name, value)| {
        !value.is_empty()
            && !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    });
    variable || words(text).any(looks_random)
}

// ---- MCP servers ----

/// How many names an object has. Its values are skipped by the parser and never kept.
#[derive(Default)]
struct Names(usize);

impl<'de> Deserialize<'de> for Names {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Count;
        impl<'de> Visitor<'de> for Count {
            type Value = Names;
            fn expecting(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                out.write_str("an object")
            }
            fn visit_unit<E>(self) -> Result<Names, E> {
                Ok(Names(0))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Names, A::Error> {
                let mut count = 0;
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {
                    count += 1;
                }
                Ok(Names(count))
            }
        }
        deserializer.deserialize_any(Count)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Words {
    One(String),
    Many(Vec<String>),
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawServer {
    command: Option<Words>,
    args: Vec<String>,
    url: Option<String>,
    #[serde(rename = "serverUrl")]
    server_url: Option<String>,
    #[serde(rename = "httpUrl")]
    http_url: Option<String>,
    env: Names,
    environment: Names,
    headers: Names,
    http_headers: Names,
    env_http_headers: Names,
    bearer_token_env_var: Option<IgnoredAny>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct McpServersFile {
    #[serde(rename = "mcpServers")]
    list: BTreeMap<String, RawServer>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ServersFile {
    servers: BTreeMap<String, RawServer>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct McpFile {
    mcp: BTreeMap<String, RawServer>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct TomlFile {
    mcp_servers: BTreeMap<String, RawServer>,
}

fn parse_servers(shape: ServerFile, text: &str) -> Result<BTreeMap<String, RawServer>, ()> {
    let list = match shape {
        ServerFile::McpServers => {
            serde_json::from_str::<McpServersFile>(text)
                .map_err(drop)?
                .list
        }
        ServerFile::Servers => {
            serde_json::from_str::<ServersFile>(text)
                .map_err(drop)?
                .servers
        }
        ServerFile::Mcp => serde_json::from_str::<McpFile>(text).map_err(drop)?.mcp,
        ServerFile::Toml => toml::from_str::<TomlFile>(text).map_err(drop)?.mcp_servers,
    };
    Ok(list)
}

struct ReadServer {
    target: Option<ServerTarget>,
    description: String,
    needs_key: bool,
    blocked: Option<&'static str>,
}

fn read_server(raw: RawServer) -> ReadServer {
    let named =
        raw.env.0 + raw.environment.0 + raw.headers.0 + raw.http_headers.0 + raw.env_http_headers.0;
    let mut needs_key = named > 0 || raw.bearer_token_env_var.is_some();
    let refused = |reason| ReadServer {
        target: None,
        description: String::new(),
        needs_key: false,
        blocked: Some(reason),
    };
    if let Some(address) = raw.http_url.or(raw.server_url).or(raw.url) {
        let Ok(mut url) = url::Url::parse(address.trim()) else {
            return refused("Its address can't be read.");
        };
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return refused("Only web addresses can be imported.");
        }
        // The query and the sign-in are where addresses carry keys, so neither comes along.
        if url.query().is_some() || !url.username().is_empty() || url.password().is_some() {
            needs_key = true;
        }
        url.set_query(None);
        url.set_fragment(None);
        if url.set_username("").is_err() || url.set_password(None).is_err() {
            return refused("Its address can't be read.");
        }
        if holds_key(url.path()) {
            return refused("Its address has a key in it. Add it yourself in Settings.");
        }
        let address = url.to_string();
        return ReadServer {
            description: address.clone(),
            target: Some(ServerTarget::Address(address)),
            needs_key,
            blocked: None,
        };
    }
    let (command, args) = match raw.command {
        Some(Words::One(command)) => (command.trim().to_owned(), raw.args),
        Some(Words::Many(mut words)) if !words.is_empty() => {
            let command = words.remove(0).trim().to_owned();
            words.extend(raw.args);
            (command, words)
        }
        _ => return refused("It has no address and no command."),
    };
    if command.is_empty() {
        return refused("It has no address and no command.");
    }
    if holds_key(&command) || args.iter().any(|arg| holds_key(arg)) {
        return refused("Its command looks like it has a key in it. Add it yourself in Settings.");
    }
    let mut shown = command.clone();
    for arg in &args {
        shown.push(' ');
        shown.push_str(arg);
    }
    ReadServer {
        description: clip(&shown, 300),
        target: Some(ServerTarget::Command { command, args }),
        needs_key,
        blocked: None,
    }
}

fn usable_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

// ---- Looking ----

fn target_name(target: &str) -> &'static str {
    TARGETS
        .iter()
        .find(|(id, _)| *id == target)
        .map_or("the agent", |(_, name)| *name)
}

fn find_servers(
    tool: &Tool,
    home: &Path,
    target: &str,
    taken: &mut HashSet<String>,
    out: &mut Vec<Found>,
    warnings: &mut Vec<String>,
) {
    let Some((shape, relative)) = tool.servers else {
        return;
    };
    if tool.id == target {
        return;
    }
    let text = match read_text(&located(tool, relative, home), MOST_CONFIG_BYTES) {
        Ok(Some(text)) if !text.trim().is_empty() => text,
        Ok(_) => return,
        Err(why) => {
            warnings.push(format!("The MCP servers of {} {why}.", tool.name));
            return;
        }
    };
    let Ok(servers) = parse_servers(shape, &text) else {
        warnings.push(format!(
            "The MCP servers of {} couldn't be read.",
            tool.name
        ));
        return;
    };
    drop(text);
    for (name, raw) in servers {
        // Misty puts its own tools in some of these files, and they are not the person's.
        if name.eq_ignore_ascii_case("misty") {
            continue;
        }
        let read = read_server(raw);
        let shown = if redact_secrets(&name) != name || words(&name).any(looks_random) {
            format!("Server {}", out.len() + 1)
        } else {
            clip(&name, 80)
        };
        let (status, note) = if let Some(why) = read.blocked {
            (SetupStatus::Blocked, Some(why.to_owned()))
        } else if !usable_name(&name) || shown != name {
            (
                SetupStatus::Blocked,
                Some(
                    "Its name can't be used by the other agent. Add it yourself in Settings."
                        .into(),
                ),
            )
        } else if !taken.insert(name.to_ascii_lowercase()) {
            (
                SetupStatus::Already,
                Some(format!(
                    "{} has a server with this name.",
                    target_name(target)
                )),
            )
        } else {
            let note = read
                .needs_key
                .then(|| "Its key stays behind. Add it yourself afterwards.".to_owned());
            (SetupStatus::Ready, note)
        };
        out.push(Found {
            item: SetupItem {
                id: format!("mcp:{}:{shown}", tool.id),
                kind: SetupKind::Mcp,
                tool: tool.name.to_owned(),
                name: shown,
                description: read.description,
                status,
                note,
            },
            source: read.target.map_or(Source::None, Source::Server),
        });
    }
}

fn find_instructions(
    tool: &Tool,
    home: &Path,
    target: &str,
    present: &str,
    out: &mut Vec<Found>,
    warnings: &mut Vec<String>,
) {
    let Some(relative) = tool.instructions else {
        return;
    };
    if tool.id == target {
        return;
    }
    let raw = match read_text(&located(tool, relative, home), MOST_INSTRUCTION_BYTES) {
        Ok(Some(text)) => text,
        Ok(None) => return,
        Err(why) => {
            warnings.push(format!("The instructions of {} {why}.", tool.name));
            return;
        }
    };
    let raw = raw.replace("\r\n", "\n");
    let text = redact_secrets(raw.trim());
    if text.is_empty() {
        return;
    }
    let (status, note) = if present.contains(&text) {
        (
            SetupStatus::Already,
            Some(format!("{} already has these.", target_name(target))),
        )
    } else if text != raw.trim() {
        (
            SetupStatus::Ready,
            Some("A key in them is left out.".to_owned()),
        )
    } else {
        (SetupStatus::Ready, None)
    };
    out.push(Found {
        item: SetupItem {
            id: format!("instructions:{}", tool.id),
            kind: SetupKind::Instructions,
            tool: tool.name.to_owned(),
            name: format!("Instructions from {}", tool.name),
            description: clip(&text, PREVIEW_CHARS),
            status,
            note,
        },
        source: Source::Instructions { text },
    });
}

async fn find_skills(
    webview: &tauri::Webview,
    state: &State<'_, MistyRuntime>,
    home: &Path,
    out: &mut Vec<Found>,
) {
    let mut seen = HashSet::new();
    for tool in TOOLS {
        for relative in tool.skills {
            let folder = located(tool, relative, home);
            if !std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_dir()) {
                continue;
            }
            // The skills page already checks a folder, reads its skills and finds the unsafe ones.
            // An empty folder is an error there and simply nothing here.
            let Ok(scan) = skills_import_local(
                webview.clone(),
                state.clone(),
                folder.to_string_lossy().into_owned(),
                None,
                Some(true),
            )
            .await
            else {
                continue;
            };
            for skill in scan.candidates {
                let (status, note) = if skill.blocked {
                    (SetupStatus::Blocked, skill.findings.first().cloned())
                } else if skill.already_exists || !seen.insert(skill.slug.clone()) {
                    (
                        SetupStatus::Already,
                        Some("Misty has a skill with this name.".to_owned()),
                    )
                } else {
                    (SetupStatus::Ready, None)
                };
                out.push(Found {
                    item: SetupItem {
                        id: format!("skill:{}:{}", tool.id, skill.slug),
                        kind: SetupKind::Skill,
                        tool: tool.name.to_owned(),
                        name: clip(&redact_secrets(&skill.name), 80),
                        description: clip(&redact_secrets(&skill.description), 300),
                        status,
                        note,
                    },
                    source: Source::Skill {
                        folder: folder.clone(),
                        slug: skill.slug,
                        sha256: skill.sha256,
                    },
                });
            }
        }
    }
}

fn installed_targets() -> Vec<SetupTarget> {
    TARGETS
        .iter()
        .filter(|(id, _)| (crate::config::host::host().installed)(id))
        .map(|(id, name)| SetupTarget { id, name })
        .collect()
}

pub(super) fn failure(error: impl Serialize) -> String {
    serde_json::to_value(error)
        .ok()
        .and_then(|value| value.get("message")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| "The agent's settings couldn't be changed.".into())
}

async fn look(
    webview: &tauri::Webview,
    state: &State<'_, MistyRuntime>,
    target: Option<&'static str>,
) -> Result<(Vec<Found>, Vec<String>), String> {
    let home = dirs::home_dir().ok_or("Misty couldn't find your home folder.")?;
    let mut found = Vec::new();
    let mut warnings = Vec::new();
    find_skills(webview, state, &home, &mut found).await;
    if let Some(target) = target {
        let inventory = engine_mcp_inventory(webview.clone(), None)
            .await
            .map_err(failure)?;
        let mut taken: HashSet<String> = inventory
            .engines
            .iter()
            .filter(|engine| engine.id == target)
            .flat_map(|engine| engine.config.entries.iter())
            .map(|entry| entry.name.to_ascii_lowercase())
            .collect();
        let (more, said) = crate::files::blocking(move || {
            let mut found = Vec::new();
            let mut warnings = Vec::new();
            let present = instructions_file(target)
                .and_then(|path| read_text(&path, MOST_CONFIG_BYTES).ok().flatten())
                .unwrap_or_default()
                .replace("\r\n", "\n");
            for tool in TOOLS {
                find_instructions(tool, &home, target, &present, &mut found, &mut warnings);
            }
            for tool in TOOLS {
                find_servers(tool, &home, target, &mut taken, &mut found, &mut warnings);
            }
            Ok((found, warnings))
        })
        .await?;
        found.extend(more);
        warnings.extend(said);
    }
    found.truncate(MOST_ITEMS);
    Ok((found, warnings))
}

fn pick_target(asked: Option<&str>, targets: &[SetupTarget]) -> Option<&'static str> {
    targets
        .iter()
        .find(|target| Some(target.id) == asked)
        .or_else(|| targets.first())
        .map(|target| target.id)
}

/// What other agent tools on this computer have that could come along. Reads, and changes nothing.
#[tauri::command]
pub async fn agent_setup_preview(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    target: Option<String>,
) -> Result<SetupPreview, String> {
    super::resolve_window_account(&webview, account)?;
    let targets = installed_targets();
    let target = pick_target(target.as_deref(), &targets);
    let (found, warnings) = look(&webview, &state, target).await?;
    Ok(SetupPreview {
        items: found.into_iter().map(|found| found.item).collect(),
        targets,
        target,
        warnings,
    })
}

// ---- Importing ----

fn add_instructions(
    store: &misty_core::storage::store::Store,
    account: &str,
    import: &str,
    target: &str,
    from: &str,
    text: &str,
) -> Result<(), String> {
    let path = instructions_file(target).ok_or("This agent has no instructions file.")?;
    let present = read_text(&path, MOST_CONFIG_BYTES)
        .map_err(|why| format!("The instructions of {} {why}.", target_name(target)))?;
    let block = format!("## From {from}\n\n{text}\n");
    let before = present.as_deref().unwrap_or_default();
    let kept = before.trim_end();
    let added = if kept.is_empty() {
        block
    } else {
        format!("\n\n{block}")
    };
    let whole = format!("{kept}{added}");
    let made = Made::Instructions {
        path: path.to_string_lossy().into_owned(),
        created: present.is_none(),
        added_bytes: added.len(),
        tail: before[kept.len()..].to_owned(),
        after_sha256: record::sha256(whole.as_bytes()),
        name: format!("Instructions from {from}"),
    };
    // Written down first, so a crash right after can still be undone.
    let row = record::add(store, account, import, &made)?;
    crate::config::support::atomic_write(&path, &whole).inspect_err(|_| {
        let _ = record::drop_row(store, row);
    })
}

async fn make(
    webview: &tauri::Webview,
    state: &State<'_, MistyRuntime>,
    account: &str,
    import: &str,
    target: Option<&'static str>,
    found: Found,
) -> Result<(), String> {
    match found.item.status {
        SetupStatus::Ready => {}
        SetupStatus::Already | SetupStatus::Blocked => {
            return Err(found
                .item
                .note
                .unwrap_or_else(|| "It can't be imported.".into()))
        }
    }
    let store = state.environment.store();
    match found.source {
        Source::None => Err("It can't be imported.".into()),
        Source::Skill {
            folder,
            slug,
            sha256,
        } => {
            let made = Made::Skill {
                skill_id: format!("managed-skill:{slug}"),
                slug: slug.clone(),
                sha256,
                name: found.item.name,
            };
            let row = record::add(&store, account, import, &made)?;
            let result = skills_import_local(
                webview.clone(),
                state.clone(),
                folder.to_string_lossy().into_owned(),
                Some(vec![slug]),
                Some(false),
            )
            .await;
            if result.is_err() {
                let _ = record::drop_row(&store, row);
            }
            result.map(drop)
        }
        Source::Instructions { text } => {
            let target = target.ok_or("Install Claude Code or Codex first.")?;
            let account = account.to_owned();
            let import = import.to_owned();
            let from = found.item.tool;
            crate::files::blocking(move || {
                add_instructions(&store, &account, &import, target, &from, &text)
            })
            .await
        }
        Source::Server(server) => {
            let target = target.ok_or("Install Claude Code or Codex first.")?;
            let name = found.item.name;
            let (url, command, args) = match &server {
                ServerTarget::Address(url) => (Some(url.clone()), None, 0),
                ServerTarget::Command { command, args } => {
                    (None, Some(command.clone()), args.len())
                }
            };
            let made = Made::Mcp {
                engine: target.to_owned(),
                name: name.clone(),
                url,
                command,
                args,
            };
            let row = record::add(&store, account, import, &made)?;
            let result = add_server(McpAddRequest {
                engine: target.to_owned(),
                name,
                target: match server {
                    ServerTarget::Address(url) => McpAddTarget::Http { url },
                    ServerTarget::Command { command, args } => {
                        McpAddTarget::Stdio { command, args }
                    }
                },
                env: Vec::new(),
                headers: Vec::new(),
                scope: None,
                if_absent: true,
            })
            .await;
            if result.is_err() {
                let _ = record::drop_row(&store, row);
            }
            result.map_err(failure)
        }
    }
}

/// Imports the picked items. Each is looked up again by its id, so the window can only name things
/// this computer really has, and never says what a file or a command should be.
#[tauri::command]
pub async fn agent_setup_import(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    request: SetupImportRequest,
) -> Result<Vec<SetupResult>, String> {
    let account = super::resolve_window_account(&webview, request.account)?;
    record::check_id(&request.import_id)?;
    let targets = installed_targets();
    let target = pick_target(request.target.as_deref(), &targets);
    if request.target.is_some() && request.target.as_deref() != target {
        return Err("That agent isn't installed on this computer.".into());
    }
    let wanted: HashSet<String> = request.items.into_iter().take(MOST_ITEMS).collect();
    let (found, _) = look(&webview, &state, target).await?;
    let mut results = Vec::new();
    let mut handled = HashSet::new();
    for found in found {
        let id = found.item.id.clone();
        if !wanted.contains(&id) || !handled.insert(id.clone()) {
            continue;
        }
        let kind = found.item.kind;
        let name = found.item.name.clone();
        let made = make(
            &webview,
            &state,
            &account,
            &request.import_id,
            target,
            found,
        )
        .await;
        results.push(SetupResult {
            id,
            kind,
            name,
            ok: made.is_ok(),
            error: made.err(),
        });
    }
    Ok(results)
}

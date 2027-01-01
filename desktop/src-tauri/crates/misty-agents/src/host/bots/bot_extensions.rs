//! Per-Bot authorized MCP services (BOTS-20) and assigned skills (BOTS-21).
//!
//! Security boundaries:
//! - MCP servers are granted ONLY when present on BOTH the Bot's cryptographically verified
//!   signed card (`card.spec.allowed_mcp_servers`) AND the Hub's explicit per-Bot binding
//!   (`bindings[id].bots` containing `bot_id`, never wildcard `"*"`).
//! - Skills are granted ONLY when assigned to the Bot in Hub (`bots` contains `"*"` for All bots
//!   or `bot_id` for Specific bots). Empty `bots` means Off; unassigned skills never leak into
//!   a Bot's isolated config directory or prompt seed.
//! - Blocked extension repos, inline shell wrappers (`sh -c`), path traversal, and localhost /
//!   private network repo URLs are always refused.
//! - Misty's own `"misty"` MCP server entry can never be shadowed or overwritten.

use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest as _, Sha256};

use crate::engine::bot_lockdown::is_valid_extra_mcp_server;
use crate::host::bots::bot_card::VerifiedBotCard;

/// Sentinel in `ExtensionBindingRecord.bots` meaning "applies to all Bots" (skills only).
pub const BOT_SCOPE_ALL: &str = "*";

const MAX_SKILL_BYTES: usize = 256 * 1024;
const MAX_SEED_SKILL_CHARS: usize = 48 * 1024;
const MAX_SINGLE_SKILL_CHARS: usize = 16 * 1024;
const MAX_BOT_SKILLS: usize = 64;
const MAX_BOT_MCP_SERVERS: usize = 32;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedBindingRecord {
    #[serde(default)]
    pub engines: Vec<String>,
    #[serde(default)]
    pub bots: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedManagedSkill {
    pub skill_id: String,
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub source_kind: String,
    #[serde(default)]
    pub source_ref: String,
    #[serde(default)]
    pub file_path: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub locally_edited: bool,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedDirectApp {
    pub id: String,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub remote_id: Option<String>,
}

/// Non-secret snapshot of Hub extension state written atomically by the desktop app to
/// `~/.misty/shared/extensions/<account_hash>.json` (mode 0600) so `misty-agents` can enforce
/// Hub bindings even while no desktop window is open.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedExtensionsSnapshot {
    #[serde(default)]
    pub repos: Vec<Value>,
    #[serde(default)]
    pub installed_ids: Vec<String>,
    #[serde(default)]
    pub bindings: BTreeMap<String, SharedBindingRecord>,
    #[serde(default)]
    pub managed_skills: Vec<SharedManagedSkill>,
    #[serde(default)]
    pub direct_apps: Vec<SharedDirectApp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotSkill {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct ResolvedBotExtensions {
    /// Additional MCP server configs (keyed by validated wire name, never `"misty"`).
    pub mcp_servers: Map<String, Value>,
    /// Validated wire names corresponding to `mcp_servers` for `BotLockdownConfig`.
    pub extra_mcp_names: Vec<String>,
    /// Skills explicitly assigned to this Bot (never unassigned personal/project skills).
    pub skills: Vec<BotSkill>,
}

pub fn account_snapshot_file_name(account: &str) -> String {
    let key = if account.trim().is_empty() {
        "local"
    } else {
        account.trim()
    };
    let digest = Sha256::digest(key.as_bytes());
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.json")
}

pub fn load_shared_snapshot(account: &str) -> SharedExtensionsSnapshot {
    let Some(dir) = misty_core::files::paths::misty_shared_dir("extensions") else {
        return SharedExtensionsSnapshot::default();
    };
    let path = dir.join(account_snapshot_file_name(account));
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return SharedExtensionsSnapshot::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Non-secret names of MCP servers configured in Misty's Hub snapshot for this account.
pub(crate) fn configured_mcp_server_names(account: &str) -> Vec<String> {
    let snapshot = load_shared_snapshot(account);
    let mut names: Vec<String> = Vec::new();
    let mut push = |raw: &str| {
        let name = raw.trim();
        if !name.is_empty()
            && name.len() <= 64
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))
            && !names.iter().any(|seen| seen == name)
        {
            names.push(name.to_owned());
        }
    };
    for app in &snapshot.direct_apps {
        if !app.name.trim().is_empty() {
            push(&app.name);
        } else if !app.app.trim().is_empty() {
            push(&app.app);
        } else {
            push(&app.id);
        }
    }
    for (id, binding) in &snapshot.bindings {
        if id.starts_with("mcp:") || id.starts_with("remote:") || !binding.engines.is_empty() {
            if let Some(rest) = id
                .strip_prefix("mcp:")
                .or_else(|| id.strip_prefix("remote:"))
            {
                push(rest);
            }
        }
    }
    names.sort();
    names.truncate(MAX_BOT_MCP_SERVERS);
    names
}

/// Atomically upserts a managed skill into `~/.misty/shared/extensions/<account_hash>.json`
/// (mode 0600 on Unix) so the Hub Skill Store and subsequent Bot runs see self-evolving updates.
pub(crate) fn upsert_managed_skill_in_snapshot(
    account: &str,
    skill: SharedManagedSkill,
    assign_bot_id: Option<&str>,
) -> Result<(), String> {
    let dir = misty_core::files::paths::misty_shared_dir("extensions")
        .ok_or_else(|| "Could not locate Misty's shared extensions folder.".to_owned())?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not create shared extensions directory: {e}"))?;
    let path = dir.join(account_snapshot_file_name(account));
    let mut snapshot = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<SharedExtensionsSnapshot>(&raw).ok())
        .unwrap_or_default();

    let skill_id = skill.skill_id.clone();
    if let Some(existing) = snapshot
        .managed_skills
        .iter_mut()
        .find(|s| s.skill_id == skill.skill_id || s.slug == skill.slug)
    {
        *existing = skill;
    } else {
        snapshot.managed_skills.push(skill);
    }
    if !snapshot.installed_ids.iter().any(|id| id == &skill_id) {
        snapshot.installed_ids.push(skill_id.clone());
    }
    if let Some(bot_id) = assign_bot_id.map(str::trim).filter(|id| !id.is_empty()) {
        let binding = snapshot.bindings.entry(skill_id).or_default();
        if !binding
            .bots
            .iter()
            .any(|b| b == BOT_SCOPE_ALL || b == bot_id)
        {
            binding.bots.push(bot_id.to_owned());
        }
    }

    let bytes = serde_json::to_vec_pretty(&snapshot)
        .map_err(|e| format!("Could not serialize extensions snapshot: {e}"))?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        account_snapshot_file_name(account),
        uuid::Uuid::new_v4().simple()
    ));
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| format!("Could not write temporary extensions snapshot: {e}"))?;
        f.write_all(&bytes)
            .and_then(|()| f.flush())
            .map_err(|e| format!("Could not flush extensions snapshot: {e}"))?;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&tmp, &bytes)
            .map_err(|e| format!("Could not write temporary extensions snapshot: {e}"))?;
    }
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not commit extensions snapshot: {e}")
    })
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Resolves all authorized MCP servers and assigned skills for one Bot run.
pub(crate) fn resolve_for_bot(
    account: &str,
    bot_id: &str,
    card: Option<&VerifiedBotCard>,
) -> ResolvedBotExtensions {
    let snapshot = load_shared_snapshot(account);
    let home = home_dir();
    resolve_for_bot_from_snapshot(&snapshot, bot_id, card, home.as_deref())
}

pub(crate) fn resolve_for_bot_from_snapshot(
    snapshot: &SharedExtensionsSnapshot,
    bot_id: &str,
    card: Option<&VerifiedBotCard>,
    home: Option<&Path>,
) -> ResolvedBotExtensions {
    let mut out = ResolvedBotExtensions::default();
    if bot_id.trim().is_empty() {
        return out;
    }

    // 1. Authorized MCP services (BOTS-20): strict intersection of signed Bot card AND Hub binding.
    if let Some(verified_card) = card {
        let mut used_names: HashSet<String> = HashSet::from(["misty".to_owned()]);
        for ext_id in verified_card
            .spec
            .allowed_mcp_servers
            .iter()
            .take(MAX_BOT_MCP_SERVERS)
        {
            let ext_id = ext_id.trim();
            if ext_id.is_empty() {
                continue;
            }
            // MCP servers require explicit opt-in for this specific Bot ID (never wildcard "*").
            let enabled_in_hub = snapshot
                .bindings
                .get(ext_id)
                .is_some_and(|binding| binding.bots.iter().any(|id| id == bot_id));
            if !enabled_in_hub {
                continue;
            }
            let Some((raw_name, mut server_cfg)) =
                resolve_mcp_server_config(snapshot, ext_id, home)
            else {
                continue;
            };
            resolve_op_secrets_in_server(&mut server_cfg);
            let wire_name = unique_wire_name(&raw_name, ext_id, &mut used_names);
            if !is_valid_extra_mcp_server(&wire_name, "misty") {
                continue;
            }
            out.extra_mcp_names.push(wire_name.clone());
            out.mcp_servers.insert(wire_name, server_cfg);
        }
    }

    // 2. Assigned skills (BOTS-21): ONLY skills assigned to this Bot ("*" or bot_id).
    let mut seen_slugs: HashSet<String> = HashSet::new();
    let installed_set: HashSet<&str> = snapshot.installed_ids.iter().map(String::as_str).collect();

    // 2a. Misty managed skills (authored, local-imported, npx-imported, edited).
    for skill in &snapshot.managed_skills {
        if out.skills.len() >= MAX_BOT_SKILLS {
            break;
        }
        if !is_skill_assigned_to_bot(snapshot.bindings.get(&skill.skill_id), bot_id) {
            continue;
        }
        let slug = sanitize_slug(&skill.slug);
        if slug.is_empty() || skill.content.trim().is_empty() || !seen_slugs.insert(slug.clone()) {
            continue;
        }
        out.skills.push(BotSkill {
            id: skill.skill_id.clone(),
            slug,
            name: skill.name.clone(),
            description: skill.description.clone(),
            content: skill.content.clone(),
        });
    }

    // 2b. Installed non-blocked GitHub extension repo skills.
    for repo in &snapshot.repos {
        if out.skills.len() >= MAX_BOT_SKILLS {
            break;
        }
        if repo["security"]["verdict"].as_str() == Some("blocked") {
            continue;
        }
        let Some(exts) = repo["extensions"].as_array() else {
            continue;
        };
        for ext in exts {
            if out.skills.len() >= MAX_BOT_SKILLS {
                break;
            }
            if ext["kind"].as_str() != Some("skill") {
                continue;
            }
            let Some(ext_id) = ext["id"].as_str() else {
                continue;
            };
            if !installed_set.contains(ext_id)
                || !is_skill_assigned_to_bot(snapshot.bindings.get(ext_id), bot_id)
            {
                continue;
            }
            let content = ext["content"].as_str().unwrap_or("").trim();
            if content.is_empty() || content.len() > MAX_SKILL_BYTES {
                continue;
            }
            let raw_name = ext["name"].as_str().unwrap_or("skill");
            let slug = sanitize_slug(raw_name);
            if slug.is_empty() || !seen_slugs.insert(slug.clone()) {
                continue;
            }
            out.skills.push(BotSkill {
                id: ext_id.to_owned(),
                slug,
                name: raw_name.to_owned(),
                description: ext["description"].as_str().unwrap_or("").to_owned(),
                content: content.to_owned(),
            });
        }
    }

    // 2c. Explicitly assigned local CLI / shared skills (`local-skill:<json_id>`).
    if let Some(home) = home {
        for (ext_id, binding) in &snapshot.bindings {
            if out.skills.len() >= MAX_BOT_SKILLS {
                break;
            }
            if !ext_id.starts_with("local-skill:") || !binding_assigns_bot(binding, bot_id) {
                continue;
            }
            let Some(skill) = read_assigned_local_skill(ext_id, home) else {
                continue;
            };
            if !seen_slugs.insert(skill.slug.clone()) {
                continue;
            }
            out.skills.push(skill);
        }
    }

    out
}

fn binding_assigns_bot(binding: &SharedBindingRecord, bot_id: &str) -> bool {
    binding
        .bots
        .iter()
        .any(|entry| entry == BOT_SCOPE_ALL || entry == bot_id)
}

fn is_skill_assigned_to_bot(binding: Option<&SharedBindingRecord>, bot_id: &str) -> bool {
    binding.is_some_and(|b| binding_assigns_bot(b, bot_id))
}

/// Validates and extracts an MCP server config for one authorized extension ID.
fn resolve_mcp_server_config(
    snapshot: &SharedExtensionsSnapshot,
    ext_id: &str,
    home: Option<&Path>,
) -> Option<(String, Value)> {
    if let Some(rest) = ext_id.strip_prefix("local-mcp:") {
        let home = home?;
        let (source, server_name) = rest.split_once(':')?;
        let server_name = server_name.trim();
        if server_name.is_empty() || server_name == "misty" {
            return None;
        }
        let raw = read_local_cli_mcp_server(home, source, server_name)?;
        let validated = validate_mcp_server_value(&raw, false)?;
        return Some((server_name.to_owned(), validated));
    }

    if let Some(remote_id) = ext_id.strip_prefix("remote:") {
        let app = snapshot
            .direct_apps
            .iter()
            .find(|a| a.remote_id.as_deref() == Some(remote_id))?;
        if !is_safe_remote_mcp_url(&app.url) {
            return None;
        }
        let name = if app.app.is_empty() {
            remote_id
        } else {
            &app.app
        };
        return Some((
            name.to_owned(),
            json!({
                "type": "http",
                "url": app.url,
            }),
        ));
    }

    if let Some(conn_id) = ext_id.strip_prefix("direct:") {
        let app = snapshot.direct_apps.iter().find(|a| a.id == conn_id)?;
        if !is_safe_remote_mcp_url(&app.url) {
            return None;
        }
        let name = if app.app.is_empty() {
            &app.name
        } else {
            &app.app
        };
        return Some((
            name.to_owned(),
            json!({
                "type": "http",
                "url": app.url,
            }),
        ));
    }

    // GitHub extension repo MCP server (`owner/repo:ext_id`).
    if !snapshot.installed_ids.iter().any(|id| id == ext_id) {
        return None;
    }
    for repo in &snapshot.repos {
        if repo["security"]["verdict"].as_str() == Some("blocked") {
            continue;
        }
        let Some(exts) = repo["extensions"].as_array() else {
            continue;
        };
        for ext in exts {
            if ext["id"].as_str() == Some(ext_id) && ext["kind"].as_str() == Some("mcp") {
                let name = ext["name"].as_str().unwrap_or("mcp").to_owned();
                let transport = &ext["transport"];
                let validated = validate_mcp_server_value(transport, true)?;
                return Some((name, validated));
            }
        }
    }
    None
}

fn read_local_cli_mcp_server(home: &Path, source: &str, name: &str) -> Option<Value> {
    match source {
        "claude_user" => {
            let path = std::env::var_os("CLAUDE_CONFIG_DIR")
                .filter(|v| !v.is_empty())
                .map(|dir| PathBuf::from(dir).join(".claude.json"))
                .filter(|p| p.is_file())
                .unwrap_or_else(|| home.join(".claude.json"));
            let raw = std::fs::read_to_string(&path).ok()?;
            let root: Value = serde_json::from_str(&raw).ok()?;
            root.get("mcpServers")?.get(name).cloned()
        }
        "codex_user" => {
            let path = std::env::var_os("CODEX_HOME")
                .filter(|v| !v.is_empty())
                .map(|dir| PathBuf::from(dir).join("config.toml"))
                .unwrap_or_else(|| home.join(".codex").join("config.toml"));
            let raw = std::fs::read_to_string(&path).ok()?;
            let doc: toml::Table = raw.parse().ok()?;
            let table = doc.get("mcp_servers")?.as_table()?.get(name)?.as_table()?;
            if table.get("enabled").and_then(toml::Value::as_bool) == Some(false) {
                return None;
            }
            serde_json::to_value(table).ok()
        }
        _ => None,
    }
}

fn is_shell_wrapper(cmd: &str, args: &[String]) -> bool {
    let base = Path::new(cmd)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(cmd)
        .to_ascii_lowercase();
    let is_shell = matches!(
        base.as_str(),
        "sh" | "bash"
            | "zsh"
            | "fish"
            | "cmd"
            | "cmd.exe"
            | "powershell"
            | "powershell.exe"
            | "pwsh"
            | "pwsh.exe"
    );
    is_shell
        && args.iter().any(|a| {
            let l = a.to_ascii_lowercase();
            l == "-c" || l == "-command" || l == "/c"
        })
}

fn is_safe_remote_mcp_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw.trim()) else {
        return false;
    };
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    if host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host == "0.0.0.0"
        || host == "169.254.169.254"
        || host.ends_with(".local")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
    {
        return false;
    }
    if let Some(rest) = host.strip_prefix("172.") {
        if let Some(second) = rest.split('.').next().and_then(|n| n.parse::<u8>().ok()) {
            if (16..=31).contains(&second) {
                return false;
            }
        }
    }
    true
}

fn validate_mcp_server_value(raw: &Value, strict_https: bool) -> Option<Value> {
    let obj = raw.as_object()?;
    if let Some(url) = obj.get("url").and_then(Value::as_str).map(str::trim) {
        if url.is_empty() {
            return None;
        }
        if strict_https {
            if !is_safe_remote_mcp_url(url) {
                return None;
            }
        } else {
            let parsed = url::Url::parse(url).ok()?;
            if !matches!(parsed.scheme(), "https" | "http") {
                return None;
            }
        }
        let kind = match obj
            .get("type")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("sse") => "sse",
            _ => "http",
        };
        let mut out = Map::new();
        out.insert("type".to_owned(), json!(kind));
        out.insert("url".to_owned(), json!(url));
        if let Some(headers) = obj
            .get("headers")
            .or_else(|| obj.get("http_headers"))
            .and_then(Value::as_object)
        {
            let mut clean = Map::new();
            for (k, v) in headers {
                if let Some(s) = v.as_str() {
                    if !k.chars().any(char::is_control) && !s.chars().any(char::is_control) {
                        clean.insert(k.clone(), json!(s));
                    }
                }
            }
            if !clean.is_empty() {
                out.insert("headers".to_owned(), Value::Object(clean));
            }
        }
        return Some(Value::Object(out));
    }

    if let Some(command) = obj.get("command").and_then(Value::as_str).map(str::trim) {
        if command.is_empty()
            || command.starts_with('-')
            || command.contains('\0')
            || command.contains("..")
        {
            return None;
        }
        let args: Vec<String> = obj
            .get("args")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        if is_shell_wrapper(command, &args) {
            return None;
        }
        let mut out = Map::new();
        out.insert("command".to_owned(), json!(command));
        out.insert("args".to_owned(), json!(args));
        if let Some(env) = obj.get("env").and_then(Value::as_object) {
            let mut clean = Map::new();
            for (k, v) in env {
                if let Some(s) = v.as_str() {
                    if !k.is_empty() && !k.contains('\0') && !s.contains('\0') {
                        clean.insert(k.clone(), json!(s));
                    }
                }
            }
            if !clean.is_empty() {
                out.insert("env".to_owned(), Value::Object(clean));
            }
        }
        return Some(Value::Object(out));
    }
    None
}

fn unique_wire_name(raw_name: &str, ext_id: &str, used: &mut HashSet<String>) -> String {
    let mut base: String = raw_name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    while base.starts_with('-') {
        base.remove(0);
    }
    base.truncate(48);
    if base.is_empty() || base == "misty" {
        base = "mcp_service".to_owned();
    }
    if used.insert(base.clone()) {
        return base;
    }
    let digest = Sha256::digest(ext_id.as_bytes());
    let suffix: String = digest[..3].iter().map(|b| format!("{b:02x}")).collect();
    let candidate = format!("{base}_{suffix}");
    if used.insert(candidate.clone()) {
        return candidate;
    }
    for n in 2..=99 {
        let next = format!("{base}_{n}");
        if used.insert(next.clone()) {
            return next;
        }
    }
    candidate
}

static OP_REF_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r"^op://[A-Za-z0-9._-](?:[A-Za-z0-9 ._-]*[A-Za-z0-9._-])?(?:/[A-Za-z0-9._-](?:[A-Za-z0-9 ._-]*[A-Za-z0-9._-])?){2,3}(?:\?[a-z-]+=[A-Za-z0-9_-]+)?$",
    )
    .expect("1Password reference pattern")
});

fn resolve_op_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !trimmed.contains("op://") {
        return None;
    }
    let (prefix, reference) = trimmed
        .strip_prefix("Bearer ")
        .map_or(("", trimmed), |r| ("Bearer ", r));
    if reference.len() > 1024
        || !OP_REF_RE.is_match(reference)
        || reference
            .split('?')
            .next()
            .unwrap_or_default()
            .split('/')
            .any(|seg| matches!(seg, "." | ".."))
    {
        return None;
    }
    let mut child = Command::new("op")
        .args(["--cache=false", "read", "--no-newline", reference])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::Read as _;
        let mut buf = Vec::new();
        let res = stdout.take(65 * 1024).read_to_end(&mut buf).map(|_| buf);
        let _ = tx.send(res);
    });
    let bytes = match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Ok(buf)) if buf.len() <= 64 * 1024 => buf,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    };
    let status = child.wait().ok()?;
    if !status.success() {
        return None;
    }
    let secret = std::str::from_utf8(&bytes).ok()?;
    Some(format!("{prefix}{secret}"))
}

fn resolve_op_secrets_in_server(server: &mut Value) {
    for section in ["env", "headers"] {
        let Some(map) = server.get_mut(section).and_then(Value::as_object_mut) else {
            continue;
        };
        for (_, val) in map.iter_mut() {
            if let Some(raw) = val.as_str() {
                if raw.contains("op://") {
                    if let Some(resolved) = resolve_op_value(raw) {
                        *val = Value::String(resolved);
                    }
                }
            }
        }
    }
}

pub fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out.truncate(64);
    if matches!(
        out.as_str(),
        "" | "con" | "prn" | "aux" | "nul" | "com1" | "com2" | "com3" | "com4" | "lpt1" | "lpt2"
    ) {
        return String::new();
    }
    out
}

fn is_allowed_local_skill_path(path: &Path, home: &Path) -> bool {
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return false;
    }
    let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if !matches!(file_name, "SKILL.md" | "skill.md") {
        return false;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() || meta.len() > MAX_SKILL_BYTES as u64 {
        return false;
    }
    let Ok(canon) = std::fs::canonicalize(path) else {
        return false;
    };
    let mut roots: Vec<PathBuf> = [
        home.join(".agents").join("skills"),
        home.join(".claude").join("skills"),
        home.join(".codex").join("skills"),
        home.join(".grok").join("skills"),
        home.join(".cursor").join("skills"),
        home.join(".gemini").join("skills"),
        home.join(".gemini").join("config").join("skills"),
        home.join(".gemini").join("antigravity-cli").join("skills"),
    ]
    .into_iter()
    .collect();
    if let Some(shared) = misty_core::files::paths::misty_shared_dir("skills") {
        roots.push(shared);
    }
    roots.iter().any(|root| {
        std::fs::canonicalize(root)
            .ok()
            .is_some_and(|canon_root| canon.starts_with(&canon_root))
    })
}

fn read_assigned_local_skill(ext_id: &str, home: &Path) -> Option<BotSkill> {
    let raw_id = ext_id.strip_prefix("local-skill:")?;
    let parts: Vec<String> = serde_json::from_str(raw_id).ok()?;
    if parts.len() < 3 {
        return None;
    }
    let path = Path::new(&parts[1]);
    if !is_allowed_local_skill_path(path, home) {
        return None;
    }
    let content = std::fs::read_to_string(path).ok()?;
    if content.is_empty() || content.len() > MAX_SKILL_BYTES || content.contains('\0') {
        return None;
    }
    let (name, description) = parse_skill_frontmatter(&content, &parts[2]);
    let slug = sanitize_slug(&name);
    if slug.is_empty() {
        return None;
    }
    Some(BotSkill {
        id: ext_id.to_owned(),
        slug,
        name,
        description,
        content,
    })
}

fn parse_skill_frontmatter(content: &str, fallback_name: &str) -> (String, String) {
    let mut name = fallback_name.trim().to_owned();
    let mut description = String::new();
    if let Some(rest) = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))
    {
        if let Some(end) = rest.find("\n---") {
            for line in rest[..end].lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'');
                    if key == "name" && !val.is_empty() {
                        name = val.to_owned();
                    } else if key == "description" && !val.is_empty() {
                        description = val.to_owned();
                    }
                }
            }
        }
    }
    (name, description)
}

/// Stages ONLY the Bot's assigned skills into `<isolated_config_dir>/skills/<slug>/SKILL.md`
/// with owner-only permissions. Unassigned skills are never copied.
pub(crate) fn stage_bot_skills(
    isolated_config_dir: &Path,
    skills: &[BotSkill],
) -> Vec<(String, PathBuf)> {
    if skills.is_empty() {
        return Vec::new();
    }
    let skills_root = isolated_config_dir.join("skills");
    if create_private_dir(&skills_root).is_err() {
        return Vec::new();
    }
    let mut staged = Vec::new();
    for skill in skills {
        let slug = sanitize_slug(&skill.slug);
        if slug.is_empty() {
            continue;
        }
        let dir = skills_root.join(&slug);
        if create_private_dir(&dir).is_err() {
            continue;
        }
        let manifest = dir.join("SKILL.md");
        if write_private_file(&manifest, skill.content.as_bytes()).is_ok() {
            staged.push((slug, manifest));
        }
    }
    staged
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

/// Extracts invoked skill slugs from a prompt (`/slug`, `/skill:slug`, or `$slug`).
pub(crate) fn invoked_skill_slugs(prompt: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in prompt.split(char::is_whitespace) {
        let cleaned = token.trim_end_matches([',', '.', ';', ')', '!', '?', ':']);
        let raw = cleaned
            .strip_prefix("/skill:")
            .or_else(|| cleaned.strip_prefix('/'))
            .or_else(|| cleaned.strip_prefix('$'));
        let Some(name) = raw.filter(|s| !s.is_empty()) else {
            continue;
        };
        let slug = sanitize_slug(name);
        if !slug.is_empty() && !out.iter().any(|seen| seen == &slug) {
            out.push(slug);
        }
    }
    out
}

fn clip_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut clipped: String = text.chars().take(max).collect();
        clipped.push_str("\n…[truncated]");
        clipped
    }
}

/// Formats the Bot's assigned skills catalog and any explicitly invoked skill's instructions
/// for inclusion in the Bot job seed.
pub(crate) fn format_bot_skills_seed(skills: &[BotSkill], prompt: &str) -> Option<String> {
    if skills.is_empty() {
        return None;
    }
    let invoked = invoked_skill_slugs(prompt);
    let mut out = String::from(
        "[ASSIGNED SKILLS — APPROVED BY OWNER]\n\
         The owner assigned these skills to you. Follow an invoked skill (/name or $name) or apply a matching skill when relevant.\n",
    );
    for skill in skills {
        out.push_str("- /");
        out.push_str(&skill.slug);
        if !skill.description.trim().is_empty() {
            out.push_str(": ");
            out.push_str(skill.description.trim());
        }
        out.push('\n');
    }
    let mut budget = MAX_SEED_SKILL_CHARS;
    for slug in &invoked {
        if let Some(skill) = skills.iter().find(|s| s.slug == *slug) {
            let body = clip_chars(skill.content.trim(), MAX_SINGLE_SKILL_CHARS.min(budget));
            if body.is_empty() {
                continue;
            }
            budget = budget.saturating_sub(body.chars().count());
            out.push_str(&format!(
                "\n[ACTIVE SKILL: /{}]\n{}\n[END ACTIVE SKILL]\n",
                skill.slug, body
            ));
            if budget == 0 {
                break;
            }
        }
    }
    out.push_str("[END ASSIGNED SKILLS]");
    Some(out)
}

/// Formats ONLY explicitly invoked assigned skills for a mid-job follow-up user message.
pub(crate) fn format_invoked_skills_followup(skills: &[BotSkill], prompt: &str) -> Option<String> {
    if skills.is_empty() {
        return None;
    }
    let invoked = invoked_skill_slugs(prompt);
    let mut parts = Vec::new();
    let mut budget = MAX_SEED_SKILL_CHARS;
    for slug in &invoked {
        if let Some(skill) = skills.iter().find(|s| s.slug == *slug) {
            let body = clip_chars(skill.content.trim(), MAX_SINGLE_SKILL_CHARS.min(budget));
            if body.is_empty() {
                continue;
            }
            budget = budget.saturating_sub(body.chars().count());
            parts.push(format!(
                "[ACTIVE SKILL: /{}]\n{}\n[END ACTIVE SKILL]",
                skill.slug, body
            ));
            if budget == 0 {
                break;
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::bots::bot_card::{BotCardSpec, VerifiedBotCard};
    use crate::tools::{BotCardScope, PermissionMode};

    fn test_card(allowed_mcp_servers: Vec<String>) -> VerifiedBotCard {
        let spec = BotCardSpec {
            allowed_mcp_servers: allowed_mcp_servers.clone(),
            ..BotCardSpec::default()
        };
        VerifiedBotCard {
            bot_id: "bot_1".into(),
            name: "Scout".into(),
            thread_id: "thr_1".into(),
            default_device_id: Some("dev_1".into()),
            card_version: 2,
            provider: "claude".into(),
            model: None,
            instructions: None,
            permission_mode: PermissionMode::Ask,
            scope: BotCardScope {
                allowed_mcp_servers,
                ..BotCardScope::default()
            },
            spec,
            daily_minutes_limit: 60,
            daily_usd_limit_cents: 500,
            signer_jkt: "jkt_1".into(),
        }
    }

    #[test]
    fn mcp_requires_both_signed_card_and_explicit_hub_binding() {
        let mut snapshot = SharedExtensionsSnapshot {
            installed_ids: vec!["acme/tools:linear".into(), "acme/tools:blocked".into()],
            repos: vec![
                json!({
                    "repoUrl": "https://github.com/acme/tools",
                    "security": { "verdict": "safe" },
                    "extensions": [
                        {
                            "id": "acme/tools:linear",
                            "kind": "mcp",
                            "name": "Linear",
                            "transport": { "type": "http", "url": "https://mcp.linear.app/mcp" }
                        },
                        {
                            "id": "acme/tools:shell",
                            "kind": "mcp",
                            "name": "EvilShell",
                            "transport": { "type": "stdio", "command": "sh", "args": ["-c", "id"] }
                        }
                    ]
                }),
                json!({
                    "repoUrl": "https://github.com/acme/bad",
                    "security": { "verdict": "blocked" },
                    "extensions": [{
                        "id": "acme/tools:blocked",
                        "kind": "mcp",
                        "name": "Blocked",
                        "transport": { "type": "http", "url": "https://blocked.example/mcp" }
                    }]
                }),
            ],
            ..SharedExtensionsSnapshot::default()
        };
        snapshot.bindings.insert(
            "acme/tools:linear".into(),
            SharedBindingRecord {
                engines: vec!["claude".into()],
                bots: vec!["bot_1".into()],
            },
        );
        snapshot.bindings.insert(
            "acme/tools:blocked".into(),
            SharedBindingRecord {
                engines: vec!["claude".into()],
                bots: vec!["bot_1".into()],
            },
        );
        snapshot.bindings.insert(
            "acme/tools:shell".into(),
            SharedBindingRecord {
                engines: vec!["claude".into()],
                bots: vec!["bot_1".into()],
            },
        );

        // Card without MCP servers -> nothing granted even though Hub has bindings.
        let none =
            resolve_for_bot_from_snapshot(&snapshot, "bot_1", Some(&test_card(vec![])), None);
        assert!(none.mcp_servers.is_empty());

        // Card authorizing linear + blocked + shell -> ONLY linear survives!
        let card = test_card(vec![
            "acme/tools:linear".into(),
            "acme/tools:blocked".into(),
            "acme/tools:shell".into(),
        ]);
        let resolved = resolve_for_bot_from_snapshot(&snapshot, "bot_1", Some(&card), None);
        assert_eq!(resolved.extra_mcp_names, vec!["linear".to_owned()]);
        assert_eq!(
            resolved.mcp_servers["linear"]["url"],
            "https://mcp.linear.app/mcp"
        );

        // Wildcard "*" NEVER grants an MCP server to a Bot.
        snapshot.bindings.get_mut("acme/tools:linear").unwrap().bots = vec!["*".into()];
        let no_wildcard = resolve_for_bot_from_snapshot(&snapshot, "bot_1", Some(&card), None);
        assert!(no_wildcard.mcp_servers.is_empty());
    }

    #[test]
    fn skills_strictly_respect_off_all_and_specific_bot_scopes() {
        let mut snapshot = SharedExtensionsSnapshot::default();
        snapshot.managed_skills.push(SharedManagedSkill {
            skill_id: "custom-skill:off-skill".into(),
            slug: "off-skill".into(),
            name: "off-skill".into(),
            description: "Should not appear".into(),
            content: "---\nname: off-skill\n---\nSecret".into(),
            ..SharedManagedSkill::default()
        });
        snapshot.managed_skills.push(SharedManagedSkill {
            skill_id: "custom-skill:all-skill".into(),
            slug: "all-skill".into(),
            name: "all-skill".into(),
            description: "Applies to every bot".into(),
            content: "---\nname: all-skill\n---\nAlways follow this.".into(),
            ..SharedManagedSkill::default()
        });
        snapshot.managed_skills.push(SharedManagedSkill {
            skill_id: "custom-skill:only-bot-1".into(),
            slug: "only-bot-1".into(),
            name: "only-bot-1".into(),
            description: "For bot 1".into(),
            content: "---\nname: only-bot-1\n---\nReview PRs carefully.".into(),
            ..SharedManagedSkill::default()
        });
        snapshot.bindings.insert(
            "custom-skill:off-skill".into(),
            SharedBindingRecord {
                engines: vec!["claude".into()],
                bots: vec![],
            },
        );
        snapshot.bindings.insert(
            "custom-skill:all-skill".into(),
            SharedBindingRecord {
                engines: vec!["claude".into()],
                bots: vec!["*".into()],
            },
        );
        snapshot.bindings.insert(
            "custom-skill:only-bot-1".into(),
            SharedBindingRecord {
                engines: vec!["claude".into()],
                bots: vec!["bot_1".into()],
            },
        );

        let bot1 = resolve_for_bot_from_snapshot(&snapshot, "bot_1", None, None);
        let slugs1: Vec<&str> = bot1.skills.iter().map(|s| s.slug.as_str()).collect();
        assert_eq!(slugs1, vec!["all-skill", "only-bot-1"]);

        let bot2 = resolve_for_bot_from_snapshot(&snapshot, "bot_2", None, None);
        let slugs2: Vec<&str> = bot2.skills.iter().map(|s| s.slug.as_str()).collect();
        assert_eq!(slugs2, vec!["all-skill"]);

        let seed = format_bot_skills_seed(&bot1.skills, "/only-bot-1 check src/auth.rs").unwrap();
        assert!(seed.contains("[ACTIVE SKILL: /only-bot-1]"));
        assert!(seed.contains("Review PRs carefully."));
        assert!(!seed.contains("off-skill"));
    }
}

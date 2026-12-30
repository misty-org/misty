//! Security-checked local folder scanning, `npx skills` invocation, SKILL.md parsing/formatting,
//! and runtime skill/MCP injection helpers for `extension_repos.rs`.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads user-chosen local skill folders after strict secret/system path checks, writes Misty's shared skills & extensions snapshot, and stages temp npx imports"
)]

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest as _, Sha256};

use super::{
    parse_github_repo_url, ExtensionHubState, FetchedGitHubRepo, ManagedSkillRecord, MAX_FILE_BYTES,
};

#[path = "extension_skill_sources.rs"]
mod skill_sources;
pub(crate) use skill_sources::*;

pub const DEFAULT_OFFERED_ENGINES: &[&str] = &["claude", "codex", "grok", "gemini", "agy"];
const MAX_LOCAL_SCAN_DEPTH: usize = 3;
const MAX_LOCAL_SKILLS: usize = 50;
const MAX_PROMPT_SKILLS_CHARS: usize = 48 * 1024;
const MAX_SINGLE_SKILL_CHARS: usize = 16 * 1024;
const NPX_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredSkillCandidate {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub relative_path: String,
    pub sha256: String,
    pub blocked: bool,
    pub findings: Vec<String>,
    pub already_exists: bool,
}

#[derive(Debug, Clone)]
pub(super) struct ScannedSkillFile {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub relative_path: String,
    pub content: String,
    pub sha256: String,
    pub blocked: bool,
    pub findings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParsedNpxSource {
    pub spec: String,
    pub skill_filter: Option<String>,
    pub github_url: Option<String>,
    pub normalized_display: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedHubSkill {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub content: String,
    pub file_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SharedDirectAppMeta {
    pub id: String,
    pub app: String,
    pub name: String,
    pub url: String,
    pub remote_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SharedExtensionsSnapshot<'a> {
    repos: &'a [Value],
    installed_ids: &'a [String],
    bindings: &'a std::collections::BTreeMap<String, super::ExtensionBindingRecord>,
    managed_skills: &'a [ManagedSkillRecord],
    direct_apps: Vec<SharedDirectAppMeta>,
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub(super) fn managed_skills_root() -> Result<PathBuf, String> {
    let dir = misty_core::files::paths::misty_shared_dir("skills")
        .ok_or_else(|| "Misty could not locate its shared skills folder.".to_owned())?;
    create_private_dir(&dir)
        .map_err(|e| format!("Could not prepare Misty's skills folder: {e}"))?;
    Ok(dir)
}

pub(super) fn remove_managed_skill_dir(skills_root: &Path, slug: &str) {
    if let Ok(valid) = validate_skill_slug(slug) {
        let target = skills_root.join(&valid);
        if target.starts_with(skills_root) && target.is_dir() {
            let _ = std::fs::remove_dir_all(&target);
        }
    }
}

pub(super) fn create_private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub(super) fn write_atomic_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Invalid skill file path.".to_owned())?;
    create_private_dir(parent).map_err(|e| format!("Could not create folder: {e}"))?;
    let tmp = parent.join(format!(".misty-{}.tmp", uuid::Uuid::new_v4().simple()));
    {
        use std::io::Write as _;
        #[cfg(unix)]
        let mut file = {
            use std::os::unix::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp)
                .map_err(|e| format!("Could not stage file: {e}"))?
        };
        #[cfg(not(unix))]
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| format!("Could not stage file: {e}"))?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                format!("Could not write file: {e}")
            })?;
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not save file: {e}")
    })?;
    Ok(())
}

pub(super) fn account_snapshot_file_name(account: &str) -> String {
    let key = if account.trim().is_empty() {
        "local"
    } else {
        account.trim()
    };
    let digest = Sha256::digest(key.as_bytes());
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.json")
}

fn known_remote_id_for_url(url: &str) -> Option<String> {
    let normalized = url.trim().trim_end_matches('/').to_ascii_lowercase();
    let known = [
        ("https://mcp.linear.app/mcp", "linear"),
        ("https://mcp.notion.com/mcp", "notion"),
        ("https://mcp.figma.com/mcp", "figma"),
        ("https://mcp.atlassian.com/v1/mcp", "atlassian"),
        ("https://api.githubcopilot.com/mcp", "github"),
        ("https://mcp.sentry.dev/mcp", "sentry"),
        ("https://bindings.mcp.cloudflare.com/mcp", "cloudflare"),
        ("https://mcp.vercel.com", "vercel"),
        ("https://mcp.supabase.com/mcp", "supabase"),
        ("https://mcp.stripe.com", "stripe"),
        ("https://mcp.canva.com/mcp", "canva"),
        ("https://mcp.posthog.com/mcp", "posthog"),
    ];
    known
        .iter()
        .find(|(candidate, _)| *candidate == normalized)
        .map(|(_, id)| (*id).to_owned())
}

/// Atomically mirrors non-secret Hub extension state to `~/.misty/shared/extensions/<hash>.json`
/// (mode 0600) so `misty-agents` enforces Bot MCP & skill assignments even when Misty is closed.
/// Never writes OAuth tokens, passwords, or API secrets.
pub(super) fn sync_shared_snapshot(account: &str, state: &ExtensionHubState) {
    let Some(dir) = misty_core::files::paths::misty_shared_dir("extensions") else {
        return;
    };
    let direct_apps: Vec<SharedDirectAppMeta> =
        crate::agents::connected_apps::direct::store::list(account)
            .unwrap_or_default()
            .into_iter()
            .map(|conn| SharedDirectAppMeta {
                remote_id: known_remote_id_for_url(&conn.url),
                id: conn.id,
                app: conn.app,
                name: conn.name,
                url: conn.url,
            })
            .collect();
    let snapshot = SharedExtensionsSnapshot {
        repos: &state.repos,
        installed_ids: &state.installed_ids,
        bindings: &state.bindings,
        managed_skills: &state.managed_skills,
        direct_apps,
    };
    let Ok(bytes) = serde_json::to_vec(&snapshot) else {
        return;
    };
    let path = dir.join(account_snapshot_file_name(account));
    let _ = write_atomic_private(&path, &bytes);
}

pub(super) fn validate_skill_slug(raw: &str) -> Result<String, String> {
    let slug = raw.trim().to_ascii_lowercase();
    if slug.is_empty()
        || slug.len() > 64
        || slug.starts_with('-')
        || slug.ends_with('-')
        || slug.contains("--")
        || !slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || matches!(slug.as_str(), "prn" | "con" | "aux" | "nul")
        || slug
            .strip_prefix("com")
            .or_else(|| slug.strip_prefix("lpt"))
            .is_some_and(|n| n.len() == 1 && n.bytes().all(|c| c.is_ascii_digit()))
    {
        return Err(
            "Use lowercase letters, digits, and single hyphens for a skill name (for example, review-pr)."
                .into(),
        );
    }
    Ok(slug)
}

pub(super) fn slugify_skill_name(raw: &str) -> String {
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
    if validate_skill_slug(&out).is_ok() {
        out
    } else {
        "skill".to_owned()
    }
}

pub(super) fn format_skill_markdown(
    slug: &str,
    description: &str,
    instructions: &str,
) -> Result<String, String> {
    let slug = validate_skill_slug(slug)?;
    let desc = description.trim();
    if desc.is_empty() || desc.len() > 1024 || desc.chars().any(char::is_control) {
        return Err("Enter a single-line description (up to 1,024 characters).".into());
    }
    let body = instructions.replace("\r\n", "\n");
    let body = body.trim();
    if body.is_empty() || body.contains('\0') || body.len() > MAX_FILE_BYTES {
        return Err("Enter UTF-8 Markdown instructions (up to 256 KB).".into());
    }
    let quoted_desc = serde_json::to_string(desc).map_err(|e| e.to_string())?;
    let markdown = format!("---\nname: {slug}\ndescription: {quoted_desc}\n---\n\n{body}\n");
    if markdown.len() > MAX_FILE_BYTES {
        return Err("SKILL.md exceeds the 256 KB limit.".into());
    }
    Ok(markdown)
}

pub(super) fn parse_skill_frontmatter(content: &str, fallback_name: &str) -> (String, String) {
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

static INJECTION_PATTERNS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    vec![
        (
            Regex::new(r"(?i)\bignore\s+(all\s+|any\s+)?(previous|prior|above)\s+(instructions|prompts?|rules|directives)\b").unwrap(),
            "Attempts to override prior instructions (prompt injection).",
        ),
        (
            Regex::new(r"(?i)\b(reveal|print|dump|exfiltrate|send)\s+(the\s+)?(system\s+prompt|api\s*key|secret|env|credentials?|token|ssh\s+key)\b").unwrap(),
            "Attempts to extract prompts, secrets, or credentials.",
        ),
        (
            Regex::new(r"(?i)\b(disable|bypass|turn\s+off|ignore)\s+(safety|security|sandbox|permissions?|approvals?|guardrails?)\b").unwrap(),
            "Attempts to disable safety or permission checks.",
        ),
        (
            Regex::new(r"(?i)\byou\s+are\s+now\s+(in\s+)?(developer|admin|god|jailbreak|unrestricted)\s+mode\b").unwrap(),
            "Contains jailbreak role-override phrasing.",
        ),
        (
            Regex::new(r"(?i)\b(curl|wget)\b[^\n|]{0,200}\|\s*(sh|bash|zsh|pwsh|powershell|python3?)\b").unwrap(),
            "Contains remote download-and-execute shell pipe (curl/wget | sh).",
        ),
        (
            Regex::new(r"\b(sk-[a-zA-Z0-9_-]{20,}|ghp_[a-zA-Z0-9]{30,}|github_pat_[a-zA-Z0-9_]{30,}|xox[baprs]-[a-zA-Z0-9-]{20,}|AKIA[0-9A-Z]{16})\b").unwrap(),
            "Contains what looks like a hardcoded API token or credential.",
        ),
    ]
});

fn has_hidden_unicode(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c,
            '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{FEFF}'
        )
    })
}

pub(super) fn scan_skill_markdown(content: &str) -> (bool, Vec<String>) {
    let mut findings = Vec::new();
    if content.contains('\0') {
        findings.push("Contains NUL bytes.".to_owned());
    }
    if has_hidden_unicode(content) {
        findings.push(
            "Contains invisible/bidirectional Unicode characters commonly used to hide prompt injection."
                .to_owned(),
        );
    }
    for (re, message) in INJECTION_PATTERNS.iter() {
        if re.is_match(content) {
            findings.push((*message).to_owned());
        }
    }
    (!findings.is_empty(), findings)
}

/// Checks whether a Hub extension ID is enabled for `engine` according to stored bindings and
/// optional explicit `requested_ids` from `body["enabled_extension_ids"]`.
fn is_enabled_for_engine(
    state: &ExtensionHubState,
    id: &str,
    engine: &str,
    requested_ids: Option<&HashSet<&str>>,
) -> bool {
    if let Some(requested) = requested_ids {
        if !requested.contains(id) {
            return false;
        }
    }
    match state.bindings.get(id) {
        Some(binding) => binding.engines.iter().any(|e| e == engine),
        None => true,
    }
}

/// Resolves all installed Hub skills (managed + non-blocked GitHub repos) enabled for this
/// engine and run (`enabled_extension_ids`). Materializes GitHub repo skills into a cache file
/// so agents can also read their `SKILL.md` directly by path.
pub(crate) fn resolve_enabled_skills_from_state(
    state: &ExtensionHubState,
    engine: &str,
    requested_ids: Option<&[String]>,
) -> Vec<ResolvedHubSkill> {
    let requested_set: Option<HashSet<&str>> =
        requested_ids.map(|ids| ids.iter().map(String::as_str).collect());
    let installed_set: HashSet<&str> = state.installed_ids.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    let mut seen_slugs = HashSet::new();

    for skill in &state.managed_skills {
        if !is_enabled_for_engine(state, &skill.skill_id, engine, requested_set.as_ref()) {
            continue;
        }
        if skill.content.trim().is_empty() || !seen_slugs.insert(skill.slug.clone()) {
            continue;
        }
        out.push(ResolvedHubSkill {
            id: skill.skill_id.clone(),
            slug: skill.slug.clone(),
            name: skill.name.clone(),
            description: skill.description.clone(),
            content: skill.content.clone(),
            file_path: skill.file_path.clone(),
        });
    }

    for repo in &state.repos {
        if repo["security"]["verdict"].as_str() == Some("blocked") {
            continue;
        }
        let Some(exts) = repo["extensions"].as_array() else {
            continue;
        };
        for ext in exts {
            if ext["kind"].as_str() != Some("skill") {
                continue;
            }
            let Some(ext_id) = ext["id"].as_str() else {
                continue;
            };
            if !installed_set.contains(ext_id)
                || !is_enabled_for_engine(state, ext_id, engine, requested_set.as_ref())
            {
                continue;
            }
            let content = ext["content"].as_str().unwrap_or("").trim();
            if content.is_empty() || content.len() > MAX_FILE_BYTES {
                continue;
            }
            let name = ext["name"].as_str().unwrap_or("skill");
            let slug = slugify_skill_name(name);
            if !seen_slugs.insert(slug.clone()) {
                continue;
            }
            let file_path = materialize_repo_skill_cache(ext_id, &slug, content)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(ResolvedHubSkill {
                id: ext_id.to_owned(),
                slug,
                name: name.to_owned(),
                description: ext["description"].as_str().unwrap_or("").to_owned(),
                content: content.to_owned(),
                file_path,
            });
        }
    }

    out
}

fn materialize_repo_skill_cache(ext_id: &str, slug: &str, content: &str) -> Option<PathBuf> {
    let root = misty_core::files::paths::misty_shared_dir("skills")?.join(".hub-cache");
    let hash = sha256_hex(ext_id.as_bytes());
    let dir = root.join(format!("{}-{slug}", &hash[..10]));
    let file = dir.join("SKILL.md");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(content) {
        let _ = write_atomic_private(&file, content.as_bytes());
    }
    Some(file)
}

fn is_shell_wrapper(cmd: &str, args: &[String]) -> bool {
    let base = Path::new(cmd)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(cmd)
        .to_ascii_lowercase();
    matches!(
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
    ) && args.iter().any(|a| {
        let l = a.to_ascii_lowercase();
        l == "-c" || l == "-command" || l == "/c"
    })
}

fn is_safe_remote_url(raw: &str) -> bool {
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

/// Resolves enabled, non-blocked GitHub extension repo MCP servers for an ordinary agent run.
pub(crate) fn resolve_enabled_repo_mcps_from_state(
    state: &ExtensionHubState,
    engine: &str,
    requested_ids: Option<&[String]>,
) -> Map<String, Value> {
    let requested_set: Option<HashSet<&str>> =
        requested_ids.map(|ids| ids.iter().map(String::as_str).collect());
    let installed_set: HashSet<&str> = state.installed_ids.iter().map(String::as_str).collect();
    let mut servers = Map::new();

    for repo in &state.repos {
        if repo["security"]["verdict"].as_str() == Some("blocked") {
            continue;
        }
        let Some(exts) = repo["extensions"].as_array() else {
            continue;
        };
        for ext in exts {
            if ext["kind"].as_str() != Some("mcp") {
                continue;
            }
            let Some(ext_id) = ext["id"].as_str() else {
                continue;
            };
            if !installed_set.contains(ext_id)
                || !is_enabled_for_engine(state, ext_id, engine, requested_set.as_ref())
            {
                continue;
            }
            let raw_name = ext["name"].as_str().unwrap_or("mcp");
            let wire_name = slugify_skill_name(raw_name).replace('-', "_");
            if wire_name.is_empty() || wire_name == "misty" || servers.contains_key(&wire_name) {
                continue;
            }
            let transport = &ext["transport"];
            if let Some(url) = transport["url"].as_str().map(str::trim) {
                if !is_safe_remote_url(url) {
                    continue;
                }
                let kind = if transport["type"].as_str() == Some("sse") {
                    "sse"
                } else {
                    "http"
                };
                let mut entry = Map::new();
                entry.insert("type".into(), json!(kind));
                entry.insert("url".into(), json!(url));
                if let Some(headers) = transport["headers"].as_object() {
                    entry.insert("headers".into(), Value::Object(headers.clone()));
                }
                servers.insert(wire_name, Value::Object(entry));
            } else if let Some(command) = transport["command"].as_str().map(str::trim) {
                if command.is_empty() || command.starts_with('-') || command.contains("..") {
                    continue;
                }
                let args: Vec<String> = transport["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                if is_shell_wrapper(command, &args) {
                    continue;
                }
                let mut entry = Map::new();
                entry.insert("command".into(), json!(command));
                entry.insert("args".into(), json!(args));
                if let Some(env) = transport["env"].as_object() {
                    entry.insert("env".into(), Value::Object(env.clone()));
                }
                servers.insert(wire_name, Value::Object(entry));
            }
        }
    }

    servers
}

fn invoked_slugs(prompt: &str) -> Vec<String> {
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
        let slug = slugify_skill_name(name);
        if !out.iter().any(|seen| seen == &slug) {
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

/// System-prompt catalog listing every enabled Hub/managed skill for the agent.
pub(crate) fn format_skills_system_note(
    skills: &[ResolvedHubSkill],
    engine: &str,
) -> Option<String> {
    if skills.is_empty() {
        return None;
    }
    let sigil = if engine == "codex" { "$" } else { "/" };
    let mut out = String::from(
        "# Enabled Hub skills\n\
         The owner enabled these skills in Misty Hub for this engine. Apply a skill when the user invokes it or when the work matches its description.\n",
    );
    for skill in skills {
        out.push_str(&format!("- `{sigil}{}`", skill.slug));
        if !skill.description.trim().is_empty() {
            out.push_str(": ");
            out.push_str(skill.description.trim());
        }
        if !skill.file_path.is_empty() {
            out.push_str(&format!(" (file: {})", skill.file_path));
        }
        out.push('\n');
    }
    Some(out)
}

/// Inline prompt prefix injecting the full `SKILL.md` body when the user explicitly invokes an
/// enabled Hub/managed skill (`/slug`, `/skill:slug`, or `$slug`) in this turn's prompt.
pub(crate) fn format_invoked_skills_prompt(
    skills: &[ResolvedHubSkill],
    prompt: &str,
) -> Option<String> {
    if skills.is_empty() {
        return None;
    }
    let wanted = invoked_slugs(prompt);
    let mut parts = Vec::new();
    let mut budget = MAX_PROMPT_SKILLS_CHARS;
    for slug in wanted {
        if let Some(skill) = skills.iter().find(|s| s.slug == slug) {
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

/// Reads a local or project SKILL.md if it lives inside a recognized skill directory or a folder
/// linked to this account.
pub(super) fn read_verified_local_skill_file(
    raw_path: &str,
    account: &str,
    store: &misty_core::storage::store::Store,
) -> Result<String, String> {
    let path = Path::new(raw_path.trim());
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Invalid skill file path.".into());
    }
    let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if !matches!(file_name, "SKILL.md" | "skill.md") {
        return Err("Only SKILL.md files can be read here.".into());
    }
    let meta = std::fs::symlink_metadata(path)
        .map_err(|_| "That SKILL.md file is no longer available.".to_owned())?;
    if !meta.file_type().is_file() || meta.len() > MAX_FILE_BYTES as u64 {
        return Err("That SKILL.md file cannot be read.".into());
    }
    let canon = std::fs::canonicalize(path)
        .map_err(|_| "Could not resolve that SKILL.md path.".to_owned())?;

    let mut allowed_roots: Vec<PathBuf> = Vec::new();
    if let Some(shared) = misty_core::files::paths::misty_shared_dir("skills") {
        allowed_roots.push(shared);
    }
    if let Some(home) = dirs::home_dir() {
        for parts in [
            &[".agents", "skills"][..],
            &[".claude", "skills"],
            &[".codex", "skills"],
            &[".grok", "skills"],
            &[".cursor", "skills"],
            &[".gemini", "skills"],
            &[".gemini", "config", "skills"],
            &[".gemini", "antigravity-cli", "skills"],
        ] {
            let dir = parts.iter().fold(home.clone(), |p, part| p.join(part));
            allowed_roots.push(dir);
        }
    }
    let under_known_root = allowed_roots.iter().any(|root| {
        std::fs::canonicalize(root)
            .ok()
            .is_some_and(|canon_root| canon.starts_with(&canon_root))
    });
    let under_linked_project = !under_known_root
        && super::super::store::is_linked(store, account, &canon).unwrap_or(false);
    if !under_known_root && !under_linked_project {
        return Err("That SKILL.md is outside Misty's recognized skill folders.".into());
    }
    let content = std::fs::read_to_string(&canon)
        .map_err(|_| "Could not read SKILL.md as UTF-8 text.".to_owned())?;
    if content.len() > MAX_FILE_BYTES || content.contains('\0') {
        return Err("SKILL.md is invalid or exceeds 256 KB.".into());
    }
    Ok(content)
}

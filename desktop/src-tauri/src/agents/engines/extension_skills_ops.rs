//! Security-checked local folder scanning, `npx skills` invocation, SKILL.md parsing/formatting,
//! and runtime skill/MCP injection helpers for `extension_repos.rs`.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads user-chosen local skill folders after strict secret/system path checks, writes Misty's shared skills & extensions snapshot, and stages temp npx imports"
)]

pub(crate) use misty_agents::starts::extension_repos::skills_ops::*;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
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

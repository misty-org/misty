//! Security-checked local folder scanning, `npx skills` invocation, SKILL.md parsing/formatting,
//! and runtime skill/MCP injection helpers for `extension_repos.rs`.

use super::{ExtensionHubState, MAX_FILE_BYTES};
use serde_json::{json, Map, Value};
use sha2::{Digest as _, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const MAX_PROMPT_SKILLS_CHARS: usize = 48 * 1024;

pub const MAX_SINGLE_SKILL_CHARS: usize = 16 * 1024;

#[derive(Debug, Clone)]
pub struct ResolvedHubSkill {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub content: String,
    pub file_path: String,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub fn write_atomic_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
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

pub fn validate_skill_slug(raw: &str) -> Result<String, String> {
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

pub fn slugify_skill_name(raw: &str) -> String {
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

/// Checks whether a Hub extension ID is enabled for `engine` according to stored bindings and
/// optional explicit `requested_ids` from `body["enabled_extension_ids"]`.
pub fn is_enabled_for_engine(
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
pub fn resolve_enabled_skills_from_state(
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

pub fn materialize_repo_skill_cache(ext_id: &str, slug: &str, content: &str) -> Option<PathBuf> {
    let root = misty_core::files::paths::misty_shared_dir("skills")?.join(".hub-cache");
    let hash = sha256_hex(ext_id.as_bytes());
    let dir = root.join(format!("{}-{slug}", &hash[..10]));
    let file = dir.join("SKILL.md");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(content) {
        let _ = write_atomic_private(&file, content.as_bytes());
    }
    Some(file)
}

pub fn is_shell_wrapper(cmd: &str, args: &[String]) -> bool {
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

pub fn is_safe_remote_url(raw: &str) -> bool {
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
pub fn resolve_enabled_repo_mcps_from_state(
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

pub fn invoked_slugs(prompt: &str) -> Vec<String> {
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

pub fn clip_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut clipped: String = text.chars().take(max).collect();
        clipped.push_str("\n…[truncated]");
        clipped
    }
}

/// System-prompt catalog listing every enabled Hub/managed skill for the agent.
pub fn format_skills_system_note(skills: &[ResolvedHubSkill], engine: &str) -> Option<String> {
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
pub fn format_invoked_skills_prompt(skills: &[ResolvedHubSkill], prompt: &str) -> Option<String> {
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

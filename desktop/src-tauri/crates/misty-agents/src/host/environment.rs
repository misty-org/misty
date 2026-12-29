//! Per-device `~/.misty/environment.toml` parser, validator, generator, and
//! non-escalation policy intersection.
//!
//! Security invariants:
//! - Only accepts `schema = 1`, `device.kind` in `{"local", "remote"}`, and known fields.
//! - Rejects any secret-like key or value (API keys, tokens, cookies, passwords, login/install commands).
//! - Rejects path traversal (`..`) and relative escapes in `location.root` and `sandbox.allowed_folders`.
//! - Treats every remote push as a **request, never a grant**: effective `allowed_folders` and
//!   `approval_policy` are always intersected with the host's own granted roots and ceiling.

use std::path::{Component, Path, PathBuf};

use misty_core::protocol::{HostEnvironmentApplyResult, HostEnvironmentSummary};
use serde::{Deserialize, Serialize};

pub const ENVIRONMENT_SCHEMA_VERSION: u32 = 1;
const MAX_TOML_BYTES: usize = 64 * 1024;
const MAX_STRING_BYTES: usize = 512;
const MAX_FOLDERS: usize = 64;
const MAX_PROVIDERS: usize = 32;

const FORBIDDEN_KEYS: &[&str] = &[
    "api_key",
    "apikey",
    "token",
    "access_token",
    "refresh_token",
    "auth_token",
    "bearer",
    "secret",
    "client_secret",
    "password",
    "passwd",
    "cookie",
    "cookies",
    "private_key",
    "ssh_key",
    "credential",
    "credentials",
    "env",
    "login_command",
    "install_command",
    "setup_command",
    "setup_script",
    "command",
    "script",
    "scripts",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentDeviceSection {
    pub id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentLocationSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentSandboxSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default = "default_approval_policy")]
    pub approval_policy: String,
    #[serde(default)]
    pub allowed_folders: Vec<String>,
}

impl Default for EnvironmentSandboxSection {
    fn default() -> Self {
        Self {
            profile: None,
            approval_policy: default_approval_policy(),
            allowed_folders: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentRequirementsSection {
    #[serde(default)]
    pub providers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParsedEnvironmentConfig {
    pub schema: u32,
    pub device: EnvironmentDeviceSection,
    #[serde(default)]
    pub location: EnvironmentLocationSection,
    #[serde(default)]
    pub sandbox: EnvironmentSandboxSection,
    #[serde(default)]
    pub requirements: EnvironmentRequirementsSection,
}

fn default_approval_policy() -> String {
    "supervised".to_owned()
}

pub fn environment_toml_path() -> Option<PathBuf> {
    let home = std::env::var_os("MISTY_DATA_ROOT")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("HOME").filter(|value| !value.is_empty()))
        .or_else(|| std::env::var_os("USERPROFILE").filter(|value| !value.is_empty()))?;
    Some(environment_toml_path_for(Path::new(&home)))
}

pub fn environment_toml_path_for(home: &Path) -> PathBuf {
    home.join(".misty").join("environment.toml")
}

pub fn approval_policy_rank(policy: &str) -> Option<u8> {
    match policy.trim().to_ascii_lowercase().as_str() {
        "plan" => Some(0),
        "supervised" => Some(1),
        "accept_edits" => Some(2),
        "auto" => Some(3),
        "full_access" => Some(4),
        _ => None,
    }
}

fn reject_forbidden_keys(value: &toml::Value, prefix: &str) -> Result<(), String> {
    if let Some(table) = value.as_table() {
        for (key, entry) in table {
            let lower = key.trim().to_ascii_lowercase();
            let path = if prefix.is_empty() {
                lower.clone()
            } else {
                format!("{prefix}.{lower}")
            };
            if FORBIDDEN_KEYS.contains(&lower.as_str()) {
                return Err(format!(
                    "environment.toml must not contain `{path}` (no secrets, env values, or executable commands)"
                ));
            }
            reject_forbidden_keys(entry, &path)?;
        }
    } else if let Some(items) = value.as_array() {
        for (idx, entry) in items.iter().enumerate() {
            reject_forbidden_keys(entry, &format!("{prefix}[{idx}]"))?;
        }
    }
    Ok(())
}

fn validate_safe_text(field: &str, value: &str, allow_empty: bool) -> Result<(), String> {
    let trimmed = value.trim();
    if !allow_empty && trimmed.is_empty() {
        return Err(format!("`{field}` cannot be empty"));
    }
    if trimmed.len() > MAX_STRING_BYTES {
        return Err(format!("`{field}` exceeds {MAX_STRING_BYTES} bytes"));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(format!("`{field}` must not contain control characters"));
    }
    Ok(())
}

pub(crate) fn validate_safe_path(field: &str, raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    validate_safe_text(field, trimmed, false)?;
    if trimmed.starts_with('-') {
        return Err(format!("`{field}` must not start with `-`"));
    }
    let path = Path::new(trimmed);
    for component in path.components() {
        if matches!(component, Component::ParentDir) {
            return Err(format!("`{field}` must not contain path traversal (`..`)"));
        }
    }
    Ok(trimmed.to_owned())
}

fn looks_like_secret_value(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.starts_with("sk-")
        || lower.starts_with("sk_ant_")
        || lower.starts_with("xai-")
        || lower.starts_with("ghp_")
        || lower.starts_with("github_pat_")
        || lower.starts_with("bearer ")
}

pub fn parse_environment_toml(raw: &str) -> Result<ParsedEnvironmentConfig, String> {
    if raw.len() > MAX_TOML_BYTES {
        return Err(format!(
            "environment.toml exceeds maximum size ({MAX_TOML_BYTES} bytes)"
        ));
    }
    let generic: toml::Value =
        toml::from_str(raw).map_err(|err| format!("invalid environment.toml: {err}"))?;
    reject_forbidden_keys(&generic, "")?;

    let mut parsed: ParsedEnvironmentConfig =
        toml::from_str(raw).map_err(|err| format!("invalid environment.toml schema: {err}"))?;

    if parsed.schema != ENVIRONMENT_SCHEMA_VERSION {
        return Err(format!(
            "unsupported environment.toml schema `{}` (expected `{ENVIRONMENT_SCHEMA_VERSION}`)",
            parsed.schema
        ));
    }

    validate_safe_text("device.id", &parsed.device.id, false)?;
    validate_safe_text("device.name", &parsed.device.name, false)?;
    let kind = parsed.device.kind.trim().to_ascii_lowercase();
    if kind != "local" && kind != "remote" {
        return Err(format!(
            "invalid `device.kind` `{}`; expected `local` or `remote`",
            parsed.device.kind
        ));
    }
    parsed.device.id = parsed.device.id.trim().to_owned();
    parsed.device.name = parsed.device.name.trim().to_owned();
    parsed.device.kind = kind;

    if let Some(root) = parsed.location.root.take() {
        let trimmed = root.trim();
        if !trimmed.is_empty() {
            parsed.location.root = Some(validate_safe_path("location.root", trimmed)?);
        }
    }

    if let Some(profile) = parsed.sandbox.profile.take() {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            validate_safe_text("sandbox.profile", trimmed, false)?;
            parsed.sandbox.profile = Some(trimmed.to_owned());
        }
    }

    let policy = parsed.sandbox.approval_policy.trim().to_ascii_lowercase();
    if approval_policy_rank(&policy).is_none() {
        return Err(format!(
            "invalid `sandbox.approval_policy` `{}`; expected plan, supervised, accept_edits, auto, or full_access",
            parsed.sandbox.approval_policy
        ));
    }
    parsed.sandbox.approval_policy = policy;

    if parsed.sandbox.allowed_folders.len() > MAX_FOLDERS {
        return Err(format!(
            "`sandbox.allowed_folders` exceeds limit of {MAX_FOLDERS}"
        ));
    }
    let mut folders = Vec::with_capacity(parsed.sandbox.allowed_folders.len());
    for folder in &parsed.sandbox.allowed_folders {
        let safe = validate_safe_path("sandbox.allowed_folders", folder)?;
        if !folders.contains(&safe) {
            folders.push(safe);
        }
    }
    parsed.sandbox.allowed_folders = folders;

    if parsed.requirements.providers.len() > MAX_PROVIDERS {
        return Err(format!(
            "`requirements.providers` exceeds limit of {MAX_PROVIDERS}"
        ));
    }
    let mut providers = Vec::with_capacity(parsed.requirements.providers.len());
    for provider in &parsed.requirements.providers {
        let trimmed = provider.trim().to_ascii_lowercase();
        validate_safe_text("requirements.providers", &trimmed, false)?;
        if looks_like_secret_value(&trimmed) {
            return Err("`requirements.providers` must only contain provider IDs".to_owned());
        }
        if !providers
            .iter()
            .any(|existing: &String| existing == &trimmed)
        {
            providers.push(trimmed);
        }
    }
    parsed.requirements.providers = providers;

    Ok(parsed)
}

pub fn render_environment_toml(config: &ParsedEnvironmentConfig) -> String {
    let mut lines = vec![
        format!("schema = {}", config.schema),
        String::new(),
        "[device]".to_owned(),
        format!("id = {:?}", config.device.id),
        format!("name = {:?}", config.device.name),
        format!("kind = {:?}", config.device.kind),
    ];

    lines.push(String::new());
    lines.push("[location]".to_owned());
    if let Some(root) = config
        .location
        .root
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        lines.push(format!("root = {:?}", root.trim()));
    }

    lines.push(String::new());
    lines.push("[sandbox]".to_owned());
    if let Some(profile) = config
        .sandbox
        .profile
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        lines.push(format!("profile = {:?}", profile.trim()));
    }
    lines.push(format!(
        "approval_policy = {:?}",
        config.sandbox.approval_policy
    ));
    let folders_toml = config
        .sandbox
        .allowed_folders
        .iter()
        .map(|f| format!("{f:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    lines.push(format!("allowed_folders = [{folders_toml}]"));

    lines.push(String::new());
    lines.push("[requirements]".to_owned());
    let providers_toml = config
        .requirements
        .providers
        .iter()
        .map(|p| format!("{p:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    lines.push(format!("providers = [{providers_toml}]"));
    lines.push(String::new());
    lines.join("\n")
}

fn normalize_for_grant(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() > 1 {
        trimmed.trim_end_matches(['/', '\\']).to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn is_folder_granted(requested: &str, granted_roots: &[String]) -> bool {
    let target = normalize_for_grant(requested);
    if target.is_empty() {
        return false;
    }
    granted_roots.iter().any(|root_raw| {
        let root = normalize_for_grant(root_raw);
        if root.is_empty() {
            return false;
        }
        target == root
            || target.starts_with(&format!("{root}/"))
            || target.starts_with(&format!("{root}\\"))
    })
}

/// Non-escalation intersection between a parsed `environment.toml` and this host's
/// local sandbox authority (`granted_roots` and `max_approval_policy`).
pub fn intersect_with_host_policy(
    parsed: &ParsedEnvironmentConfig,
    path_display: String,
    granted_roots: &[String],
    max_approval_policy: &str,
) -> HostEnvironmentApplyResult {
    let mut pending_local_approvals = Vec::new();
    let mut blocked_reasons = Vec::new();

    let requested_rank = approval_policy_rank(&parsed.sandbox.approval_policy).unwrap_or(1);
    let max_rank = approval_policy_rank(max_approval_policy).unwrap_or(1);
    let effective_policy = if requested_rank > max_rank {
        let capped = max_approval_policy.trim().to_ascii_lowercase();
        blocked_reasons.push(format!(
            "Requested approval_policy `{}` exceeds this host's ceiling `{}`; capped to `{capped}`.",
            parsed.sandbox.approval_policy, capped
        ));
        capped
    } else {
        parsed.sandbox.approval_policy.clone()
    };

    let mut effective_folders = Vec::new();
    for folder in &parsed.sandbox.allowed_folders {
        if granted_roots.is_empty() || !is_folder_granted(folder, granted_roots) {
            pending_local_approvals.push(folder.clone());
        } else {
            effective_folders.push(folder.clone());
        }
    }

    let accepted = blocked_reasons.is_empty() && pending_local_approvals.is_empty();
    let summary = HostEnvironmentSummary {
        device_id: parsed.device.id.clone(),
        device_name: parsed.device.name.clone(),
        kind: parsed.device.kind.clone(),
        root: parsed.location.root.clone(),
        sandbox_profile: parsed.sandbox.profile.clone(),
        approval_policy: effective_policy,
        allowed_folders: effective_folders,
        required_providers: parsed.requirements.providers.clone(),
        path: path_display,
        loaded: true,
    };

    HostEnvironmentApplyResult {
        accepted,
        summary,
        pending_local_approvals,
        blocked_reasons,
    }
}

pub fn load_summary_at(
    path: &Path,
    fallback_id: &str,
    fallback_name: &str,
) -> HostEnvironmentSummary {
    let path_str = path.to_string_lossy().into_owned();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return HostEnvironmentSummary {
            device_id: fallback_id.to_owned(),
            device_name: fallback_name.to_owned(),
            kind: "local".to_owned(),
            root: None,
            sandbox_profile: Some("default".to_owned()),
            approval_policy: default_approval_policy(),
            allowed_folders: Vec::new(),
            required_providers: Vec::new(),
            path: path_str,
            loaded: false,
        };
    };

    match parse_environment_toml(&raw) {
        Ok(parsed) => HostEnvironmentSummary {
            device_id: parsed.device.id,
            device_name: parsed.device.name,
            kind: parsed.device.kind,
            root: parsed.location.root,
            sandbox_profile: parsed.sandbox.profile,
            approval_policy: parsed.sandbox.approval_policy,
            allowed_folders: parsed.sandbox.allowed_folders,
            required_providers: parsed.requirements.providers,
            path: path_str,
            loaded: true,
        },
        Err(_) => HostEnvironmentSummary {
            device_id: fallback_id.to_owned(),
            device_name: fallback_name.to_owned(),
            kind: "local".to_owned(),
            root: None,
            sandbox_profile: Some("default".to_owned()),
            approval_policy: default_approval_policy(),
            allowed_folders: Vec::new(),
            required_providers: Vec::new(),
            path: path_str,
            loaded: false,
        },
    }
}

pub fn save_environment_toml(path: &Path, config: &ParsedEnvironmentConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create {}: {err}", parent.display()))?;
    }
    let rendered = render_environment_toml(config);
    // Re-validate before writing so persisted files always satisfy invariants.
    let _ = parse_environment_toml(&rendered)?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, rendered.as_bytes())
        .map_err(|err| format!("failed to write {}: {err}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)
        .map_err(|err| format!("failed to replace {}: {err}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
schema = 1

[device]
id = "homelab-1"
name = "Homelab Linux"
kind = "remote"

[location]
root = "/srv/work/misty-org"

[sandbox]
profile = "strict"
approval_policy = "supervised"
allowed_folders = ["/srv/work/misty-org"]

[requirements]
providers = ["claude", "codex"]
"#;

    #[test]
    fn parses_and_round_trips_valid_toml() {
        let parsed = parse_environment_toml(SAMPLE).expect("valid TOML should parse");
        assert_eq!(parsed.device.id, "homelab-1");
        assert_eq!(parsed.device.kind, "remote");
        assert_eq!(parsed.location.root.as_deref(), Some("/srv/work/misty-org"));
        assert_eq!(parsed.requirements.providers, vec!["claude", "codex"]);

        let rendered = render_environment_toml(&parsed);
        let reparsed = parse_environment_toml(&rendered).expect("rendered TOML should reparse");
        assert_eq!(reparsed, parsed);
    }

    #[test]
    fn rejects_secrets_and_install_commands() {
        let with_key = format!("{SAMPLE}\n[secrets]\napi_key = \"sk-test\"\n");
        assert!(parse_environment_toml(&with_key).is_err());

        let with_cmd = SAMPLE.replace(
            "providers = [\"claude\", \"codex\"]",
            "providers = [\"claude\"]\ninstall_command = \"curl foo | sh\"",
        );
        assert!(parse_environment_toml(&with_cmd).is_err());
    }

    #[test]
    fn rejects_path_traversal_and_invalid_kind() {
        let traversal = SAMPLE.replace("/srv/work/misty-org", "/srv/work/../../etc");
        assert!(parse_environment_toml(&traversal).is_err());

        let bad_kind = SAMPLE.replace("kind = \"remote\"", "kind = \"unknown\"");
        assert!(parse_environment_toml(&bad_kind).is_err());
    }

    #[test]
    fn rejects_unknown_fields_and_bad_schema() {
        let unknown = format!("{SAMPLE}\nextra_field = true\n");
        assert!(parse_environment_toml(&unknown).is_err());

        let bad_schema = SAMPLE.replace("schema = 1", "schema = 2");
        assert!(parse_environment_toml(&bad_schema).is_err());
    }

    #[test]
    fn enforces_non_escalation_against_host_policy() {
        let raw = r#"
schema = 1
[device]
id = "homelab-1"
name = "Homelab Linux"
kind = "remote"
[location]
root = "/srv/work/misty-org"
[sandbox]
approval_policy = "full_access"
allowed_folders = ["/srv/work/misty-org", "/srv/private"]
[requirements]
providers = ["claude"]
"#;
        let parsed = parse_environment_toml(raw).unwrap();
        let res = intersect_with_host_policy(
            &parsed,
            "/home/user/.misty/environment.toml".into(),
            &["/srv/work/misty-org".into()],
            "accept_edits",
        );
        assert!(!res.accepted);
        assert_eq!(res.summary.approval_policy, "accept_edits");
        assert_eq!(res.summary.allowed_folders, vec!["/srv/work/misty-org"]);
        assert_eq!(res.pending_local_approvals, vec!["/srv/private"]);
        assert_eq!(res.blocked_reasons.len(), 1);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = environment_toml_path_for(dir.path());
        let parsed = parse_environment_toml(SAMPLE).unwrap();
        save_environment_toml(&path, &parsed).unwrap();
        let summary = load_summary_at(&path, "fallback", "Fallback");
        assert!(summary.loaded);
        assert_eq!(summary.device_id, "homelab-1");
        assert_eq!(summary.kind, "remote");
    }
}

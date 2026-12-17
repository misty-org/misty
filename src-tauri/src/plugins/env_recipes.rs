use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::Webview;

use super::protocol;
use crate::project::person_window;

pub const MAX_RECIPE_BYTES: usize = 128 * 1024;
pub const MAX_COMMAND_BYTES: usize = 32 * 1024;

const ALLOWED_RECIPE_BINS: [&str; 13] = [
    "docker",
    "podman",
    "orb",
    "colima",
    "limactl",
    "ssh",
    "scp",
    "modal",
    "e2b",
    "fly",
    "flyctl",
    "vagrant",
    "devcontainer",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvRecipeSpec {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub checkout_mode: Option<String>,
    pub create: String,
    pub suspend: Option<String>,
    pub resume: Option<String>,
    pub destroy: Option<String>,
}

static RECIPE_APPROVALS: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(load_approvals(&default_approvals_path())));

fn approvals() -> MutexGuard<'static, HashMap<String, String>> {
    RECIPE_APPROVALS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn default_approvals_path() -> PathBuf {
    storage::keychain::data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("plugin_env_recipe_approvals.json")
}

fn load_approvals(path: &PathBuf) -> HashMap<String, String> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_approvals(path: &PathBuf, map: &HashMap<String, String>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(map) {
        let _ = std::fs::write(path, bytes);
    }
}

pub fn valid_recipe_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=64).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(*b, b'.' | b'_' | b'-')
        })
}

pub fn recipe_content_hash(raw_json: &str) -> String {
    hex::encode(Sha256::digest(raw_json.as_bytes()))
}

pub fn split_command_argv(cmd: &str) -> Result<Vec<String>, String> {
    if cmd.contains('\0') || cmd.contains('\n') || cmd.contains('\r') {
        return Err("Recipe command must be a single line without NUL bytes.".into());
    }
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = cmd.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '\\' if !in_single => {
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    return Err("Trailing backslash in recipe command.".into());
                }
            }
            c if c.is_ascii_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            ';' | '|' | '&' | '`' | '<' | '>' if !in_single && !in_double => {
                return Err(format!("Shell metacharacter '{ch}' is not permitted in recipe commands."));
            }
            '$' if !in_single && chars.peek() == Some(&'(') => {
                return Err("Command substitution '$(' is not permitted in recipe commands.".into());
            }
            other => current.push(other),
        }
    }
    if in_single || in_double {
        return Err("Unclosed quote in recipe command.".into());
    }
    if !current.is_empty() {
        args.push(current);
    }
    if args.is_empty() {
        return Err("Recipe command cannot be empty.".into());
    }
    Ok(args)
}

fn is_forbidden_mount_source(src: &str) -> bool {
    let trimmed = src.trim();
    if trimmed.is_empty()
        || trimmed == "/"
        || trimmed == "~"
        || trimmed.starts_with("~/")
        || trimmed == "$HOME"
        || trimmed.starts_with("$HOME/")
        || trimmed == "${HOME}"
        || trimmed.starts_with("${HOME}/")
    {
        return true;
    }
    if trimmed == "/Users" || trimmed == "/home" {
        return true;
    }
    for prefix in ["/Users/", "/home/"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let trimmed_rest = rest.trim_end_matches('/');
            if trimmed_rest.is_empty() || !trimmed_rest.contains('/') {
                return true;
            }
        }
    }
    false
}

pub fn validate_command_safety(cmd: &str) -> Result<Vec<String>, String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_COMMAND_BYTES {
        return Err("Recipe command must be between 1 and 32768 bytes.".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    for forbidden in [
        "stricthostkeychecking=no",
        "stricthostkeychecking no",
        "userknownhostsfile=/dev/null",
        "userknownhostsfile /dev/null",
        "userknownhostsfile=none",
        "userknownhostsfile none",
    ] {
        if lower.contains(forbidden) {
            return Err("Disabling SSH host-key verification is not permitted.".into());
        }
    }
    let argv = split_command_argv(trimmed)?;
    let bin = Path::new(&argv[0])
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !ALLOWED_RECIPE_BINS.contains(&bin.as_str()) {
        return Err(format!("Executable {bin:?} is not in the allowed environment recipe provider list."));
    }
    for (idx, arg) in argv.iter().enumerate() {
        if arg == "-v" || arg == "--volume" {
            if let Some(spec) = argv.get(idx + 1) {
                let src = spec.split(':').next().unwrap_or("");
                if is_forbidden_mount_source(src) {
                    return Err("Mounting the host root or home directory is not permitted.".into());
                }
            }
        } else if let Some(spec) = arg.strip_prefix("--volume=").or_else(|| arg.strip_prefix("-v=")) {
            let src = spec.split(':').next().unwrap_or("");
            if is_forbidden_mount_source(src) {
                return Err("Mounting the host root or home directory is not permitted.".into());
            }
        } else if arg == "--mount" {
            if let Some(spec) = argv.get(idx + 1) {
                for part in spec.split(',') {
                    if let Some(src) = part.strip_prefix("source=").or_else(|| part.strip_prefix("src=")) {
                        if is_forbidden_mount_source(src) {
                            return Err("Mounting the host root or home directory is not permitted.".into());
                        }
                    }
                }
            }
        } else if let Some(spec) = arg.strip_prefix("--mount=") {
            for part in spec.split(',') {
                if let Some(src) = part.strip_prefix("source=").or_else(|| part.strip_prefix("src=")) {
                    if is_forbidden_mount_source(src) {
                        return Err("Mounting the host root or home directory is not permitted.".into());
                    }
                }
            }
        }
    }
    Ok(argv)
}

pub fn parse_and_validate_recipe(raw_json: &str) -> Result<EnvRecipeSpec, String> {
    if raw_json.len() > MAX_RECIPE_BYTES || raw_json.contains('\0') {
        return Err("Environment recipe exceeds 128 KB or contains NUL bytes.".into());
    }
    let spec: EnvRecipeSpec = serde_json::from_str(raw_json)
        .map_err(|e| format!("Invalid environment recipe JSON: {e}"))?;
    if spec.schema_version != 1 {
        return Err("Environment recipe requires schemaVersion 1.".into());
    }
    if !valid_recipe_id(&spec.id) {
        return Err(format!("Invalid environment recipe id {:?}.", spec.id));
    }
    let name = spec.name.trim();
    if name.is_empty() || name.len() > 128 {
        return Err("Environment recipe name must be 1..128 characters.".into());
    }
    if let Some(desc) = &spec.description {
        let d = desc.trim();
        if d.is_empty() || d.len() > 1024 {
            return Err("Environment recipe description must be 1..1024 characters.".into());
        }
    }
    if let Some(mode) = &spec.checkout_mode {
        if mode != "orca-worktree" && mode != "provisioned-root" {
            return Err(format!("Unsupported checkoutMode {mode:?}."));
        }
    }
    if spec.suspend.is_some() != spec.resume.is_some() {
        return Err("suspend and resume must be declared together.".into());
    }
    validate_command_safety(&spec.create)?;
    if let Some(cmd) = &spec.suspend {
        validate_command_safety(cmd)?;
    }
    if let Some(cmd) = &spec.resume {
        validate_command_safety(cmd)?;
    }
    if let Some(cmd) = &spec.destroy {
        if cmd.trim() != "none" {
            validate_command_safety(cmd)?;
        }
    }
    Ok(spec)
}

pub fn per_container_known_hosts(install_id: &str, recipe_id: &str) -> PathBuf {
    storage::keychain::data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("env-recipes")
        .join(format!("{install_id}-{recipe_id}.known_hosts"))
}

pub fn build_phase_invocation(
    install_id: &str,
    spec: &EnvRecipeSpec,
    phase: &str,
) -> Result<(String, Vec<String>, PathBuf), String> {
    let raw_cmd = match phase {
        "create" => spec.create.as_str(),
        "suspend" => spec
            .suspend
            .as_deref()
            .ok_or_else(|| "Recipe does not declare a suspend command.".to_owned())?,
        "resume" => spec
            .resume
            .as_deref()
            .ok_or_else(|| "Recipe does not declare a resume command.".to_owned())?,
        "destroy" => match spec.destroy.as_deref() {
            Some(c) if c.trim() != "none" => c,
            _ => return Err("Recipe does not allow destroy.".into()),
        },
        other => return Err(format!("Unknown recipe phase {other:?}.")),
    };
    let argv = validate_command_safety(raw_cmd)?;
    let program = argv[0].clone();
    let mut args = argv[1..].to_vec();
    let known_hosts = per_container_known_hosts(install_id, &spec.id);
    let bin = Path::new(&program)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if bin == "ssh" || bin == "scp" {
        let mut prefixed = vec![
            "-o".to_owned(),
            "BatchMode=yes".to_owned(),
            "-o".to_owned(),
            "StrictHostKeyChecking=accept-new".to_owned(),
            "-o".to_owned(),
            format!("UserKnownHostsFile={}", known_hosts.display()),
        ];
        prefixed.extend(args);
        args = prefixed;
    }
    Ok((program, args, known_hosts))
}

pub fn detect_container_provider() -> Option<&'static str> {
    let path_var = std::env::var_os("PATH")?;
    for provider in ["docker", "podman", "orb", "colima"] {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(provider);
            if candidate.is_file() {
                return Some(provider);
            }
            #[cfg(windows)]
            {
                let exe = dir.join(format!("{provider}.exe"));
                if exe.is_file() {
                    return Some(provider);
                }
            }
        }
    }
    None
}

#[tauri::command]
pub fn ext_env_recipe_provider(webview: Webview) -> Result<Value, String> {
    person_window(&webview)?;
    let provider = detect_container_provider();
    Ok(json!({
        "provider": provider,
        "available": provider.is_some(),
    }))
}

#[tauri::command]
pub fn ext_env_recipe_approve(
    webview: Webview,
    install_id: String,
    recipe_id: String,
    content_hash: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    if !valid_recipe_id(&recipe_id) {
        return Err("Invalid environment recipe id.".into());
    }
    let clean_hash = content_hash.trim().to_ascii_lowercase();
    if clean_hash.len() != 64 || !clean_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Approval requires a 64-character SHA-256 hex digest.".into());
    }
    let key = format!("{id}:{recipe_id}");
    let mut map = approvals();
    map.insert(key, clean_hash.clone());
    save_approvals(&default_approvals_path(), &map);
    Ok(json!({ "approved": true, "hash": clean_hash }))
}

#[tauri::command]
pub fn ext_env_recipe_run(
    webview: Webview,
    install_id: String,
    recipe_json: String,
    approved_hash: String,
    phase: String,
    workspace_dir: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    let spec = parse_and_validate_recipe(&recipe_json)?;
    let actual_hash = recipe_content_hash(&recipe_json);
    let expected = approved_hash.trim().to_ascii_lowercase();
    if actual_hash != expected {
        return Err("Recipe content hash does not match approved hash.".into());
    }
    let approval_key = format!("{id}:{}", spec.id);
    if approvals().get(&approval_key).map(String::as_str) != Some(actual_hash.as_str()) {
        return Err("Environment recipe commands require explicit user approval first.".into());
    }
    let canon_dir = std::fs::canonicalize(&workspace_dir)
        .map_err(|_| "Workspace directory does not exist.".to_owned())?;
    if !canon_dir.is_dir() {
        return Err("Workspace path must be a directory.".into());
    }
    let (program, args, known_hosts) = build_phase_invocation(&id, &spec, &phase)?;
    if let Some(parent) = known_hosts.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let output = Command::new(&program)
        .args(&args)
        .current_dir(&canon_dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("MISTY_WORKSPACE_DIR", &canon_dir)
        .env("MISTY_CONTAINER_KNOWN_HOSTS", &known_hosts)
        .output()
        .map_err(|e| format!("Failed to launch {program}: {e}"))?;
    Ok(json!({
        "ok": output.status.success(),
        "status": output.status.code(),
        "stdout": String::from_utf8_lossy(&output.stdout),
        "stderr": String::from_utf8_lossy(&output.stderr),
        "phase": phase,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_orca_vm_recipe_and_builds_docker_and_ssh_invocations() {
        let raw = r#"{
            "schemaVersion": 1,
            "id": "docker-dev",
            "name": "Docker Dev",
            "description": "Isolated Ubuntu dev container",
            "checkoutMode": "orca-worktree",
            "create": "docker run -d --name misty-dev -v ${MISTY_WORKSPACE_DIR}:/workspace ubuntu:24.04 sleep infinity",
            "suspend": "docker pause misty-dev",
            "resume": "docker unpause misty-dev",
            "destroy": "docker rm -f misty-dev"
        }"#;
        let spec = parse_and_validate_recipe(raw).unwrap();
        assert_eq!(spec.id, "docker-dev");
        assert_eq!(recipe_content_hash(raw).len(), 64);

        let (prog, args, _) = build_phase_invocation("file-dev", &spec, "create").unwrap();
        assert_eq!(prog, "docker");
        assert_eq!(args[0], "run");
        assert_eq!(build_phase_invocation("file-dev", &spec, "suspend").unwrap().1, vec!["pause", "misty-dev"]);
        assert_eq!(build_phase_invocation("file-dev", &spec, "resume").unwrap().1, vec!["unpause", "misty-dev"]);
        assert_eq!(build_phase_invocation("file-dev", &spec, "destroy").unwrap().1, vec!["rm", "-f", "misty-dev"]);

        let ssh_raw = r#"{
            "schemaVersion": 1,
            "id": "ssh-box",
            "name": "SSH Box",
            "create": "ssh -p 2222 dev@127.0.0.1 uname -a",
            "destroy": "none"
        }"#;
        let ssh_spec = parse_and_validate_recipe(ssh_raw).unwrap();
        let (sprog, sargs, kh) = build_phase_invocation("file-dev", &ssh_spec, "create").unwrap();
        assert_eq!(sprog, "ssh");
        assert!(sargs.contains(&"StrictHostKeyChecking=accept-new".to_owned()));
        assert!(sargs.iter().any(|a| a.starts_with("UserKnownHostsFile=") && a.contains("file-dev-ssh-box.known_hosts")));
        assert!(kh.to_string_lossy().ends_with("file-dev-ssh-box.known_hosts"));
        assert!(build_phase_invocation("file-dev", &ssh_spec, "destroy").is_err());
    }

    #[test]
    fn rejects_unsafe_mounts_ssh_bypass_shell_chars_and_unpaired_suspend() {
        for bad_cmd in [
            "ssh -o StrictHostKeyChecking=no dev@127.0.0.1",
            "ssh -o UserKnownHostsFile=/dev/null dev@127.0.0.1",
            "docker run -v ~:/host ubuntu",
            "docker run -v $HOME:/host ubuntu",
            "docker run --volume /Users/alice:/host ubuntu",
            "docker run --mount type=bind,source=/,target=/host ubuntu",
            "docker run ubuntu; rm -rf /",
            "docker run ubuntu | cat",
            "docker run $(whoami)",
            "bash -c 'echo hi'",
        ] {
            assert!(validate_command_safety(bad_cmd).is_err(), "should reject {bad_cmd}");
        }

        let unpaired = r#"{
            "schemaVersion": 1,
            "id": "bad-suspend",
            "name": "Bad",
            "create": "docker run -d ubuntu",
            "suspend": "docker pause x"
        }"#;
        assert!(parse_and_validate_recipe(unpaired).is_err());
    }
}

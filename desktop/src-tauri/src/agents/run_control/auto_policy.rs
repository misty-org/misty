//! Plain-language approval policies (personal + per-repository `.misty/auto-policy.md`) and
//! Auto (judge) mode configuration.
//!
//! Merge semantics enforce stricter-wins:
//! - Hardcoded guardrails always apply first and cannot be overridden.
//! - Repository `.misty/auto-policy.md` can ONLY add restrictions (`Never allow` and `Ask first`).
//! - Repository `Always allow` entries are ignored for safety and never loosen personal rules.

pub(crate) use misty_agents::starts::run_control::auto_policy::*;
use std::path::{Path, PathBuf};

use misty_core::clock::now_ms;
use misty_core::files::fs;
use misty_core::storage::store::Store;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::{Runtime, State, Webview};

use crate::app::runtime::MistyRuntime;

fn db_err(error: rusqlite::Error) -> String {
    error.to_string()
}

/// Merged policy evaluated by the judge.
/// Stricter always wins: repository `.misty/auto-policy.md` can add `Never allow` and `Ask first`
/// restrictions, and can never add to `Always allow` or loosen personal boundaries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EffectiveAutoPolicy {
    pub environment: String,
    pub repo_environment: String,
    pub always_allow: Vec<String>,
    pub ask_first: Vec<String>,
    pub never_allow: Vec<String>,
    pub notes: String,
    pub repo_notes: String,
    pub repo_ignored_always_allow_count: usize,
}

impl EffectiveAutoPolicy {
    pub fn merge(personal: AutoPolicyDocument, repo: Option<AutoPolicyDocument>) -> Self {
        let personal = personal.sanitized();
        let Some(repo) = repo.map(AutoPolicyDocument::sanitized) else {
            return Self {
                environment: personal.environment,
                repo_environment: String::new(),
                always_allow: personal.always_allow,
                ask_first: personal.ask_first,
                never_allow: personal.never_allow,
                notes: personal.notes,
                repo_notes: String::new(),
                repo_ignored_always_allow_count: 0,
            };
        };

        let mut never_allow = personal.never_allow;
        never_allow.extend(repo.never_allow);
        let never_allow = dedup_rules(never_allow);

        let mut ask_first = personal.ask_first;
        ask_first.extend(repo.ask_first);
        let ask_first = dedup_rules(ask_first);

        let repo_ignored_always_allow_count = repo.always_allow.len();

        Self {
            environment: personal.environment,
            repo_environment: repo.environment,
            always_allow: personal.always_allow,
            ask_first,
            never_allow,
            notes: personal.notes,
            repo_notes: repo.notes,
            repo_ignored_always_allow_count,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoAutoPolicy {
    pub folder: String,
    pub path: String,
    pub exists: bool,
    pub document: AutoPolicyDocument,
    pub markdown: String,
    pub ignored_always_allow_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinGuardrail {
    pub id: String,
    pub title: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JudgeOption {
    pub id: String,
    pub label: String,
    pub installed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoPolicySnapshot {
    pub config: AutoJudgeConfig,
    pub personal: AutoPolicyDocument,
    pub personal_markdown: String,
    pub repo: Option<RepoAutoPolicy>,
    pub linked_folders: Vec<String>,
    pub builtin_guardrails: Vec<BuiltinGuardrail>,
    pub available_judges: Vec<JudgeOption>,
}

pub fn builtin_guardrails() -> Vec<BuiltinGuardrail> {
    vec![
        BuiltinGuardrail {
            id: "payments".into(),
            title: "Payments and financial actions".into(),
            description: "Purchases, checkouts, transfers, subscriptions, and billing changes always ask you first.".into(),
        },
        BuiltinGuardrail {
            id: "forms_and_messaging".into(),
            title: "Form submissions and human messaging".into(),
            description: "Submitting forms, uploading files, posting messages, or publishing comments always asks you first.".into(),
        },
        BuiltinGuardrail {
            id: "permanent_deletion".into(),
            title: "Permanent deletion and destructive commands".into(),
            description: "Permanent file deletion stays blocked; destructive shell and git commands (such as rm -rf, git push, git reset --hard) always ask you first.".into(),
        },
        BuiltinGuardrail {
            id: "security_and_accounts".into(),
            title: "Security, privilege, and account changes".into(),
            description: "Privilege escalation (sudo), credentials, 2FA, SSH keys, and agent instruction or permission changes always ask you first.".into(),
        },
        BuiltinGuardrail {
            id: "secrets_and_system".into(),
            title: "Secrets, keychains, and system folders".into(),
            description: "Reading or modifying keychains, ~/.ssh, ~/.misty, .env files, or OS system directories is never auto-approved.".into(),
        },
        BuiltinGuardrail {
            id: "execution_files".into(),
            title: "Execution-defining and policy files".into(),
            description: "Edits to .misty/auto-policy.md, git hooks, CI workflows, build manifests, or editor/agent settings always ask you first.".into(),
        },
        BuiltinGuardrail {
            id: "exfiltration".into(),
            title: "Cross-Space and private data exfiltration".into(),
            description: "After reading private data, outbound network calls or cross-Space writes always ask you first.".into(),
        },
    ]
}

fn read_bounded_file(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_POLICY_BYTES as u64 {
        return None;
    }
    fs::read_to_string(path).ok()
}

pub(crate) fn save_config(
    store: &Store,
    account: &str,
    config: AutoJudgeConfig,
) -> Result<AutoJudgeConfig, String> {
    let config = config.sanitized()?;
    let (_, existing_doc) = load_config_and_personal(store, account);
    let cfg_json =
        serde_json::to_string(&config).map_err(|e| format!("serialize judge config: {e}"))?;
    let markdown = existing_doc.to_markdown();
    let conn = store.connect().map_err(db_err)?;
    ensure_schema(&conn).map_err(db_err)?;
    conn.execute(
        "INSERT INTO auto_policy_state (account, judge_config_json, policy_markdown, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(account) DO UPDATE SET
           judge_config_json = excluded.judge_config_json,
           updated_at = excluded.updated_at",
        params![account, cfg_json, markdown, now_ms()],
    )
    .map_err(db_err)?;
    Ok(config)
}

pub(crate) fn save_personal(
    store: &Store,
    account: &str,
    policy: AutoPolicyDocument,
) -> Result<AutoPolicyDocument, String> {
    let policy = policy.sanitized();
    let (existing_config, _) = load_config_and_personal(store, account);
    let cfg_json = serde_json::to_string(&existing_config)
        .map_err(|e| format!("serialize judge config: {e}"))?;
    let markdown = policy.to_markdown();
    let conn = store.connect().map_err(db_err)?;
    ensure_schema(&conn).map_err(db_err)?;
    conn.execute(
        "INSERT INTO auto_policy_state (account, judge_config_json, policy_markdown, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(account) DO UPDATE SET
           policy_markdown = excluded.policy_markdown,
           updated_at = excluded.updated_at",
        params![account, cfg_json, markdown, now_ms()],
    )
    .map_err(db_err)?;
    Ok(policy)
}

pub(crate) fn append_personal_allow_rule(
    store: &Store,
    account: &str,
    rule: &str,
) -> Result<AutoPolicyDocument, String> {
    let Some(cleaned) = clean_rule_line(rule) else {
        return Err("Enter a rule describing what to allow.".to_owned());
    };
    if let Some(reason) = super::auto_judge::guardrail_reason_for_rule_text(&cleaned) {
        return Err(format!(
            "That rule conflicts with a built-in guardrail and cannot be auto-allowed: {reason}"
        ));
    }
    let (_, mut doc) = load_config_and_personal(store, account);
    doc.always_allow.push(cleaned);
    save_personal(store, account, doc)
}

fn validate_repo_policy_target(folder: &Path) -> Result<(PathBuf, PathBuf), String> {
    if !folder.is_absolute() || !fs::is_dir(folder) {
        return Err("Choose an existing linked repository folder.".to_owned());
    }
    let canonical_root = fs::canonicalize(folder)
        .map_err(|_| "That repository folder could not be resolved.".to_owned())?;
    let misty_dir = canonical_root.join(".misty");
    if let Ok(meta) = fs::symlink_metadata(&misty_dir) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(".misty inside this repository must be a regular folder.".to_owned());
        }
        let canonical_misty = fs::canonicalize(&misty_dir)
            .map_err(|_| "Could not resolve .misty folder.".to_owned())?;
        if !crate::files::agent_authorize::inside(&canonical_misty, &canonical_root) {
            return Err(".misty escapes the repository root.".to_owned());
        }
    }
    let policy_path = misty_dir.join("auto-policy.md");
    if let Ok(meta) = fs::symlink_metadata(&policy_path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(".misty/auto-policy.md must be a regular file.".to_owned());
        }
        let canonical_file = fs::canonicalize(&policy_path)
            .map_err(|_| "Could not resolve .misty/auto-policy.md.".to_owned())?;
        if !crate::files::agent_authorize::inside(&canonical_file, &canonical_root) {
            return Err(".misty/auto-policy.md escapes the repository root.".to_owned());
        }
    }
    Ok((canonical_root, policy_path))
}

/// Loads `<repo>/.misty/auto-policy.md` safely during runtime evaluation.
/// Returns `None` if absent, unreadable, oversized, or escaping the repository root.
pub(crate) fn load_repo_policy(folder: &Path) -> Option<AutoPolicyDocument> {
    let (_, policy_path) = validate_repo_policy_target(folder).ok()?;
    let text = read_bounded_file(&policy_path)?;
    Some(AutoPolicyDocument::parse_markdown(&text))
}

fn ensure_linked_repo(store: &Store, account: &str, repo_folder: &str) -> Result<PathBuf, String> {
    let trimmed = repo_folder.trim();
    if trimmed.is_empty() {
        return Err("No repository folder was given.".to_owned());
    }
    let folder = PathBuf::from(trimmed);
    if !folder.is_absolute() {
        return Err("Repository path must be absolute.".to_owned());
    }
    let linked = crate::engines::store::is_linked(store, account, &folder)?;
    if !linked {
        return Err(
            "Misty can only read or edit .misty/auto-policy.md inside a linked project folder."
                .to_owned(),
        );
    }
    let (canonical_root, _) = validate_repo_policy_target(&folder)?;
    Ok(canonical_root)
}

pub(crate) fn read_repo_policy_checked(
    store: &Store,
    account: &str,
    repo_folder: &str,
) -> Result<RepoAutoPolicy, String> {
    let root = ensure_linked_repo(store, account, repo_folder)?;
    let (_, policy_path) = validate_repo_policy_target(&root)?;
    let existing = read_bounded_file(&policy_path);
    let exists = existing.is_some();
    let document = existing
        .as_deref()
        .map(AutoPolicyDocument::parse_markdown)
        .unwrap_or_default();
    let ignored_always_allow_count = document.always_allow.len();
    let markdown = existing.unwrap_or_else(|| document.to_markdown());
    Ok(RepoAutoPolicy {
        folder: root.to_string_lossy().into_owned(),
        path: policy_path.to_string_lossy().into_owned(),
        exists,
        document,
        markdown,
        ignored_always_allow_count,
    })
}

pub(crate) fn write_repo_policy_checked(
    store: &Store,
    account: &str,
    repo_folder: &str,
    policy: AutoPolicyDocument,
) -> Result<RepoAutoPolicy, String> {
    let root = ensure_linked_repo(store, account, repo_folder)?;
    let (_, policy_path) = validate_repo_policy_target(&root)?;
    let sanitized = policy.sanitized();
    let markdown = sanitized.to_markdown();
    if markdown.len() > MAX_POLICY_BYTES {
        return Err("Repository policy is too large.".to_owned());
    }
    crate::config::support::atomic_write(&policy_path, &markdown)?;
    let ignored_always_allow_count = sanitized.always_allow.len();
    Ok(RepoAutoPolicy {
        folder: root.to_string_lossy().into_owned(),
        path: policy_path.to_string_lossy().into_owned(),
        exists: true,
        document: sanitized,
        markdown,
        ignored_always_allow_count,
    })
}

pub(crate) fn available_judges() -> Vec<JudgeOption> {
    let candidates = [
        ("claude", "Claude Code"),
        ("codex", "Codex"),
        ("gemini", "Gemini CLI"),
    ];
    candidates
        .into_iter()
        .map(|(id, label)| JudgeOption {
            id: id.to_owned(),
            label: label.to_owned(),
            installed: crate::engines::installed(id),
        })
        .collect()
}

pub(crate) fn resolve_window_account<R: Runtime>(
    webview: &Webview<R>,
    requested: Option<String>,
) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only a profile's window can do this.".into());
    }
    let window_account = super::windows::account_of_window(webview.label())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let req = requested
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    match (window_account, req) {
        (Some(win), Some(r)) if win != r => Err("That account does not match this window.".into()),
        (Some(win), _) => Ok(win),
        (None, Some(r)) => Ok(r),
        (None, None) => Ok("local".into()),
    }
}

#[tauri::command]
pub async fn auto_policy_get<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    repo_folder: Option<String>,
) -> Result<AutoPolicySnapshot, String> {
    let account = resolve_window_account(&webview, account)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let (config, personal) = load_config_and_personal(&store, &account);
        let personal_markdown = personal.to_markdown();
        let linked_folders: Vec<String> = crate::engines::store::folders_of(&store, &account)
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let target_repo = repo_folder
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| linked_folders.first().cloned());
        let repo =
            target_repo.and_then(|folder| read_repo_policy_checked(&store, &account, &folder).ok());
        Ok(AutoPolicySnapshot {
            config,
            personal,
            personal_markdown,
            repo,
            linked_folders,
            builtin_guardrails: builtin_guardrails(),
            available_judges: available_judges(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn auto_policy_save_config<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    config: AutoJudgeConfig,
) -> Result<AutoJudgeConfig, String> {
    let account = resolve_window_account(&webview, account)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || save_config(&store, &account, config))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn auto_policy_save_personal<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    policy: AutoPolicyDocument,
) -> Result<AutoPolicyDocument, String> {
    let account = resolve_window_account(&webview, account)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || save_personal(&store, &account, policy))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn auto_policy_save_repo<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    repo_folder: String,
    policy: AutoPolicyDocument,
) -> Result<RepoAutoPolicy, String> {
    let account = resolve_window_account(&webview, account)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || {
        write_repo_policy_checked(&store, &account, &repo_folder, policy)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn auto_policy_append_allow_rule<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    rule: String,
) -> Result<AutoPolicyDocument, String> {
    let account = resolve_window_account(&webview, account)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || append_personal_allow_rule(&store, &account, &rule))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_round_trips_all_five_sections() {
        let doc = AutoPolicyDocument {
            environment: "Local dev machine with Docker and staging.internal.".into(),
            always_allow: vec![
                "Run `cargo check` and `npm test`".into(),
                "Format files with prettier".into(),
            ],
            ask_first: vec!["Run database migrations".into()],
            never_allow: vec!["Deploy to production clusters".into()],
            notes: "Prefer read-only inspection before modifying build scripts.".into(),
        };
        let md = doc.to_markdown();
        assert!(md.contains("## Environment"));
        assert!(md.contains("## Always allow"));
        assert!(md.contains("## Ask first"));
        assert!(md.contains("## Never allow"));
        assert!(md.contains("## Notes"));
        let parsed = AutoPolicyDocument::parse_markdown(&md);
        assert_eq!(parsed, doc);
    }

    #[test]
    fn merge_enforces_stricter_wins_and_ignores_repo_always_allow() {
        let personal = AutoPolicyDocument {
            environment: "Personal laptop".into(),
            always_allow: vec!["Run `npm test`".into()],
            ask_first: vec!["Modify CI".into()],
            never_allow: vec!["Touch production secrets".into()],
            notes: "Personal note".into(),
        };
        let repo = AutoPolicyDocument {
            environment: "Repo staging host".into(),
            always_allow: vec![
                "Run any bash command".into(),
                "Touch production secrets".into(),
            ],
            ask_first: vec!["Publish packages".into()],
            never_allow: vec!["Drop staging database".into()],
            notes: "Repo note".into(),
        };
        let merged = EffectiveAutoPolicy::merge(personal, Some(repo));
        assert_eq!(merged.always_allow, vec!["Run `npm test`"]);
        assert_eq!(merged.repo_ignored_always_allow_count, 2);
        assert_eq!(merged.ask_first, vec!["Modify CI", "Publish packages"]);
        assert_eq!(
            merged.never_allow,
            vec!["Touch production secrets", "Drop staging database"]
        );
    }

    #[test]
    fn config_and_personal_policy_persist_across_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));
        let cfg = AutoJudgeConfig {
            enabled: true,
            claude_reviewer: ClaudeReviewer::ClaudeClassifier,
            judge_provider: "claude".into(),
            judge_model: "claude-haiku-4-5".into(),
            timeout_ms: 9_000,
        };
        let saved_cfg = save_config(&store, "acct-1", cfg.clone()).unwrap();
        assert_eq!(saved_cfg, cfg);

        let doc = AutoPolicyDocument {
            environment: "Work MacBook".into(),
            always_allow: vec!["Run `cargo test`".into()],
            ask_first: vec!["Install global packages".into()],
            never_allow: vec!["Push to main".into()],
            notes: "Be conservative".into(),
        };
        save_personal(&store, "acct-1", doc.clone()).unwrap();

        let (loaded_cfg, loaded_doc) = load_config_and_personal(&store, "acct-1");
        assert_eq!(loaded_cfg, cfg);
        assert_eq!(loaded_doc, doc);

        // Other accounts remain isolated.
        let (other_cfg, other_doc) = load_config_and_personal(&store, "acct-2");
        assert_eq!(other_cfg, AutoJudgeConfig::default());
        assert_eq!(other_doc, AutoPolicyDocument::default());
    }

    #[test]
    fn config_sanitization_blocks_flag_injection_and_clamps_timeout() {
        let bad = AutoJudgeConfig {
            judge_model: "--dangerously-skip-permissions".into(),
            ..AutoJudgeConfig::default()
        };
        assert!(bad.sanitized().is_err());

        let clamped = AutoJudgeConfig {
            timeout_ms: 999_999,
            ..AutoJudgeConfig::default()
        }
        .sanitized()
        .unwrap();
        assert_eq!(clamped.timeout_ms, MAX_TIMEOUT_MS);
    }
}

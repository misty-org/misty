use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

#[path = "extension_skills_ops.rs"]
mod skills_ops;

pub use skills_ops::DiscoveredSkillCandidate;
pub(crate) use skills_ops::{
    format_invoked_skills_prompt, format_skills_system_note, ResolvedHubSkill,
};

#[path = "extension_github.rs"]
mod github;
pub(crate) use github::*;

#[path = "extension_store.rs"]
mod extension_store;
pub(crate) use extension_store::*;

#[path = "extension_companion_files.rs"]
mod companion_files;
pub(crate) use companion_files::*;

pub(super) const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_TREE_SCAN_FILES: usize = 35;

const MANIFEST_CANDIDATES: &[&str] = &[
    "misty-extensions.json",
    ".claude-plugin/marketplace.json",
    ".claude-plugin/plugin.json",
    ".mcp.json",
    "mcp.json",
    "server.json",
];

const BINARY_EXTENSIONS: &[&str] = &[
    ".exe",
    ".dll",
    ".so",
    ".dylib",
    ".bin",
    ".wasm",
    ".msi",
    ".dmg",
    ".pkg",
    ".appimage",
    ".elf",
    ".class",
    ".jar",
    ".pyc",
    ".pyo",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedRepoFile {
    pub path: String,
    pub content: Option<String>,
    pub is_binary: bool,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedGitHubRepo {
    pub repo_url: String,
    pub owner: String,
    pub repo: String,
    pub default_branch: String,
    pub commit_sha: String,
    pub description: Option<String>,
    pub files: Vec<FetchedRepoFile>,
    pub truncated: bool,
    pub digest_sha256: String,
}

#[derive(Deserialize)]
struct RepoMeta {
    default_branch: String,
    description: Option<String>,
}

#[derive(Deserialize)]
struct CommitMeta {
    sha: String,
}

#[derive(Deserialize)]
struct TreeResponse {
    tree: Vec<TreeEntry>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    entry_type: String,
    size: Option<usize>,
}

/// Fetches a public GitHub repository's extension manifests, SKILL.md files, and
/// risky file indicators read-only over HTTPS, pinned to the exact commit SHA.
/// Never runs git hooks, clones code to disk, or executes scripts.
#[tauri::command]
pub async fn extensions_fetch_github<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    repo_url: String,
) -> Result<FetchedGitHubRepo, String> {
    super::commands::person_window(&webview)?;
    fetch_github_repo_inner(&repo_url).await
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionBindingRecord {
    pub engines: Vec<String>,
    pub bots: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedSkillRecord {
    pub skill_id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub content: String,
    /// `"authored"` | `"local"` | `"npx"` | `"repo"`
    pub source_kind: String,
    pub source_ref: String,
    pub file_path: String,
    pub sha256: String,
    pub locally_edited: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSkillsResult {
    pub source: String,
    pub source_kind: String,
    pub candidates: Vec<DiscoveredSkillCandidate>,
    pub imported: Vec<ManagedSkillRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSkillResult {
    /// `"updated"` | `"up_to_date"` | `"confirm_overwrite"`
    pub status: String,
    pub skill: Option<ManagedSkillRecord>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillContentView {
    pub content: String,
    pub editable: bool,
    pub source_kind: String,
    pub source_ref: String,
    pub locally_edited: bool,
    pub file_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionHubState {
    pub repos: Vec<serde_json::Value>,
    pub installed_ids: Vec<String>,
    pub bindings: BTreeMap<String, ExtensionBindingRecord>,
    #[serde(default)]
    pub managed_skills: Vec<ManagedSkillRecord>,
}

fn window_account<R: tauri::Runtime>(webview: &tauri::Webview<R>) -> Result<String, String> {
    crate::agents::run_control::windows::account_of_window(webview.label())
        .ok_or_else(|| "This window has no signed-in account.".to_owned())
}

#[tauri::command]
pub async fn extensions_state_load<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
) -> Result<ExtensionHubState, String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let store = state.environment.store();
    let loaded = load_state(&store, &account)?;
    skills_ops::sync_shared_snapshot(&account, &loaded);
    Ok(loaded)
}

#[tauri::command]
pub async fn extensions_repo_save<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    repo: serde_json::Value,
) -> Result<(), String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let repo_url = repo["repoUrl"]
        .as_str()
        .ok_or_else(|| "Missing repoUrl.".to_owned())?;
    let (_, _, canonical) = parse_github_repo_url(repo_url)?;
    let commit_sha = repo["commitSha"].as_str().unwrap_or_default();
    let digest_sha256 = repo["digestSha256"].as_str().unwrap_or_default();
    let store = state.environment.store();
    save_repo_row(
        &store,
        &account,
        &canonical,
        commit_sha,
        digest_sha256,
        &repo,
    )?;
    sync_snapshot(&store, &account);
    Ok(())
}

#[tauri::command]
pub async fn extensions_repo_remove<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    repo_url: String,
) -> Result<(), String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let (_, _, canonical) = parse_github_repo_url(&repo_url)?;
    let store = state.environment.store();
    remove_repo_row(&store, &account, &canonical)?;
    sync_snapshot(&store, &account);
    Ok(())
}

#[tauri::command]
pub async fn extensions_install_save<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    extension_id: String,
    installed: bool,
    engines: Vec<String>,
    bots: Vec<String>,
) -> Result<(), String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    if extension_id.trim().is_empty() {
        return Err("Missing extensionId.".to_owned());
    }
    let store = state.environment.store();
    save_install_row(
        &store,
        &account,
        extension_id.trim(),
        installed,
        &engines,
        &bots,
    )?;
    sync_snapshot(&store, &account);
    Ok(())
}

fn default_engines() -> Vec<String> {
    skills_ops::DEFAULT_OFFERED_ENGINES
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

fn persist_imported_skills(
    store: &Store,
    account: &str,
    skills_root: &Path,
    scanned: &[skills_ops::ScannedSkillFile],
    source_kind: &str,
    source_ref: &str,
    selected_slugs: Option<&[String]>,
) -> Result<Vec<ManagedSkillRecord>, String> {
    let selected: Option<HashSet<String>> = selected_slugs.map(|list| {
        list.iter()
            .map(|s| skills_ops::slugify_skill_name(s))
            .collect()
    });
    let current = load_state(store, account)?;
    let mut imported = Vec::new();
    for item in scanned {
        if item.blocked {
            continue;
        }
        if let Some(selected) = selected.as_ref() {
            if !selected.contains(&item.slug) {
                continue;
            }
        }
        let slug = skills_ops::validate_skill_slug(&item.slug)?;
        let file_path = skills_root.join(&slug).join("SKILL.md");
        skills_ops::write_atomic_private(&file_path, item.content.as_bytes())?;
        let skill_id = format!("managed-skill:{slug}");
        let record = ManagedSkillRecord {
            skill_id: skill_id.clone(),
            slug,
            name: item.name.clone(),
            description: item.description.clone(),
            content: item.content.clone(),
            source_kind: source_kind.to_owned(),
            source_ref: source_ref.to_owned(),
            file_path: file_path.to_string_lossy().into_owned(),
            sha256: item.sha256.clone(),
            locally_edited: false,
            updated_at: now_ms(),
        };
        upsert_managed_skill(store, account, &record)?;
        let existing_binding = current.bindings.get(&skill_id);
        let engines = existing_binding
            .map(|b| b.engines.clone())
            .unwrap_or_else(default_engines);
        let bots = existing_binding.map(|b| b.bots.clone()).unwrap_or_default();
        save_install_row(store, account, &skill_id, true, &engines, &bots)?;
        imported.push(record);
    }
    sync_snapshot(store, account);
    Ok(imported)
}

fn to_candidates(
    scanned: &[skills_ops::ScannedSkillFile],
    existing_slugs: &HashSet<String>,
) -> Vec<DiscoveredSkillCandidate> {
    scanned
        .iter()
        .map(|s| DiscoveredSkillCandidate {
            slug: s.slug.clone(),
            name: s.name.clone(),
            description: s.description.clone(),
            relative_path: s.relative_path.clone(),
            sha256: s.sha256.clone(),
            blocked: s.blocked,
            findings: s.findings.clone(),
            already_exists: existing_slugs.contains(&s.slug),
        })
        .collect()
}

/// Scans or imports `SKILL.md` skills from a validated local folder into Misty's shared skills
/// directory (`~/.misty/shared/skills/<slug>/SKILL.md`).
#[tauri::command]
pub async fn skills_import_local<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    folder_path: String,
    selected_slugs: Option<Vec<String>>,
    preview_only: Option<bool>,
) -> Result<ImportSkillsResult, String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let store = state.environment.store();
    let preview = preview_only.unwrap_or(false);
    tokio::task::spawn_blocking(move || {
        let canon = skills_ops::validate_local_skills_folder(&folder_path)?;
        let source_display = canon.to_string_lossy().into_owned();
        let scanned = skills_ops::scan_skills_directory(&canon)?;
        if scanned.is_empty() {
            return Err("No SKILL.md files were found in that folder.".into());
        }
        let current = load_state(&store, &account)?;
        let existing_slugs: HashSet<String> = current
            .managed_skills
            .iter()
            .map(|s| s.slug.clone())
            .collect();
        let candidates = to_candidates(&scanned, &existing_slugs);
        if preview {
            return Ok(ImportSkillsResult {
                source: source_display,
                source_kind: "local".into(),
                candidates,
                imported: Vec::new(),
            });
        }
        let skills_root = skills_ops::managed_skills_root()?;
        let imported = persist_imported_skills(
            &store,
            &account,
            &skills_root,
            &scanned,
            "local",
            &source_display,
            selected_slugs.as_deref(),
        )?;
        if imported.is_empty() {
            return Err(
                "No safe skills were selected to import. Blocked skills cannot be imported.".into(),
            );
        }
        Ok(ImportSkillsResult {
            source: source_display,
            source_kind: "local".into(),
            candidates,
            imported,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Scans or imports skills from an `npx skills` command, package spec, `skills.sh` URL, or
/// `owner/repo` using fixed arguments (never `sh -c`) inside an isolated temp directory, falling
/// back to read-only GitHub HTTPS fetch for `owner/repo` sources if `npx` is unavailable.
#[tauri::command]
pub async fn skills_import_npx<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    source: String,
    selected_slugs: Option<Vec<String>>,
    preview_only: Option<bool>,
) -> Result<ImportSkillsResult, String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let parsed = skills_ops::parse_npx_source(&source)?;
    let scanned = match skills_ops::fetch_npx_skills(&parsed).await {
        Ok(found) if !found.is_empty() => found,
        Err(npx_err) => {
            if let Some(github_url) = parsed.github_url.as_deref() {
                let repo = fetch_github_repo_inner(github_url)
                    .await
                    .map_err(|_| npx_err)?;
                let from_gh =
                    skills_ops::skills_from_github_repo(&repo, parsed.skill_filter.as_deref());
                if from_gh.is_empty() {
                    return Err("No SKILL.md files were found in that repository.".into());
                }
                from_gh
            } else {
                return Err(npx_err);
            }
        }
        Ok(_) => return Err("No SKILL.md files were found in that package.".into()),
    };

    let store = state.environment.store();
    let preview = preview_only.unwrap_or(false);
    let source_ref = parsed.normalized_display;
    tokio::task::spawn_blocking(move || {
        let current = load_state(&store, &account)?;
        let existing_slugs: HashSet<String> = current
            .managed_skills
            .iter()
            .map(|s| s.slug.clone())
            .collect();
        let candidates = to_candidates(&scanned, &existing_slugs);
        if preview {
            return Ok(ImportSkillsResult {
                source: source_ref,
                source_kind: "npx".into(),
                candidates,
                imported: Vec::new(),
            });
        }
        let skills_root = skills_ops::managed_skills_root()?;
        let imported = persist_imported_skills(
            &store,
            &account,
            &skills_root,
            &scanned,
            "npx",
            &source_ref,
            selected_slugs.as_deref(),
        )?;
        if imported.is_empty() {
            return Err(
                "No safe skills were selected to import. Blocked skills cannot be imported.".into(),
            );
        }
        Ok(ImportSkillsResult {
            source: source_ref,
            source_kind: "npx".into(),
            candidates,
            imported,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn skill_governance_get<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<String, String> {
    super::commands::person_window(&webview)?;
    Ok(misty_core::protocol::proposals::load_skill_governance()
        .as_str()
        .to_owned())
}

#[tauri::command]
pub fn skill_governance_set<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    mode: String,
) -> Result<String, String> {
    super::commands::person_window(&webview)?;
    let parsed =
        misty_core::protocol::proposals::SkillGovernanceMode::parse(&mode).ok_or_else(|| {
            "Governance mode must be frozen, supervised, or self_evolving.".to_owned()
        })?;
    misty_core::protocol::proposals::save_skill_governance(parsed)?;
    Ok(parsed.as_str().to_owned())
}

#[tauri::command]
pub fn agent_proposals_list<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    conversation_id: Option<String>,
) -> Result<misty_core::protocol::proposals::AgentProposalsFile, String> {
    super::commands::person_window(&webview)?;
    let mut file = misty_core::protocol::proposals::load_proposals_file();
    if let Some(cid) = conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        file.proposals
            .retain(|p| p.conversation_id.is_empty() || p.conversation_id == cid);
        file.secret_requests
            .retain(|r| r.conversation_id.is_empty() || r.conversation_id == cid);
    }
    Ok(file)
}

#[tauri::command]
pub fn agent_proposal_resolve<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: String,
    kind: String,
    status: String,
) -> Result<bool, String> {
    super::commands::person_window(&webview)?;
    let clean_status = status.trim();
    if !matches!(clean_status, "approved" | "declined" | "saved" | "applied") {
        return Err("Invalid proposal resolution status.".into());
    }
    if kind.trim() == "secret_request" {
        misty_core::protocol::proposals::set_secret_request_status(id.trim(), clean_status)
    } else {
        misty_core::protocol::proposals::set_proposal_status(id.trim(), clean_status)
    }
}

/// Creates a new custom skill or saves edits to an existing managed/Hub skill's `SKILL.md`
/// (and optional validated companion files alongside it).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn skills_save_custom<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    skill_id: Option<String>,
    name: String,
    description: String,
    instructions: String,
    overwrite: Option<bool>,
    from_agent: Option<bool>,
    files: Option<Vec<SkillCompanionFile>>,
) -> Result<ManagedSkillRecord, String> {
    super::commands::person_window(&webview)?;
    if from_agent.unwrap_or(false)
        && misty_core::protocol::proposals::load_skill_governance()
            == misty_core::protocol::proposals::SkillGovernanceMode::Frozen
    {
        return Err(
            "Skill changes are Frozen in Skill Store governance. Change governance mode in the Hub before approving agent edits."
                .into(),
        );
    }
    let account = window_account(&webview)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let slug = skills_ops::validate_skill_slug(&name)?;
        let markdown = skills_ops::format_skill_markdown(&slug, &description, &instructions)?;
        let (blocked, findings) = skills_ops::scan_skill_markdown(&markdown);
        if blocked {
            return Err(format!("Refused to save skill: {}", findings.join(" ")));
        }
        let companion_files = match files.as_deref() {
            Some(list) if !list.is_empty() => validate_companion_files(list)?,
            _ => Vec::new(),
        };

        let current = load_state(&store, &account)?;
        let existing_id = skill_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let existing_managed = existing_id.and_then(|id| {
            load_managed_skill_by_id(&store, &account, id)
                .ok()
                .flatten()
        });

        let previous_slug = existing_managed
            .as_ref()
            .map(|existing| existing.slug.clone());

        let (resolved_id, source_kind, source_ref, locally_edited) =
            if let Some(existing) = existing_managed {
                let edited = existing.source_kind != "authored";
                (
                    existing.skill_id,
                    existing.source_kind,
                    existing.source_ref,
                    edited,
                )
            } else if let Some(id) = existing_id {
                // Editing an installed GitHub repo skill: preserve its ID & bindings, mark locally edited.
                let repo_url = current
                    .repos
                    .iter()
                    .find(|repo| {
                        repo["extensions"]
                            .as_array()
                            .is_some_and(|exts| exts.iter().any(|e| e["id"].as_str() == Some(id)))
                    })
                    .and_then(|repo| repo["repoUrl"].as_str())
                    .unwrap_or("")
                    .to_owned();
                if !repo_url.is_empty() {
                    (id.to_owned(), "repo".to_owned(), repo_url, true)
                } else {
                    (id.to_owned(), "authored".to_owned(), String::new(), false)
                }
            } else {
                let new_id = format!("managed-skill:{slug}");
                let already = current
                    .managed_skills
                    .iter()
                    .any(|s| s.skill_id == new_id || s.slug == slug);
                if already && !overwrite.unwrap_or(false) {
                    return Err(format!(
                        "A skill named \"{slug}\" already exists. Choose another name or edit it."
                    ));
                }
                (new_id, "authored".to_owned(), String::new(), false)
            };

        let skills_root = skills_ops::managed_skills_root()?;
        let skill_dir = skills_root.join(&slug);
        let file_path = skill_dir.join("SKILL.md");
        skills_ops::write_atomic_private(&file_path, markdown.as_bytes())?;
        write_companion_files_safely(&skill_dir, &companion_files)?;
        if let Some(old_slug) = previous_slug.as_deref() {
            if old_slug != slug {
                skills_ops::remove_managed_skill_dir(&skills_root, old_slug);
            }
        }

        let record = ManagedSkillRecord {
            skill_id: resolved_id.clone(),
            slug: slug.clone(),
            name: slug,
            description: description.trim().to_owned(),
            sha256: skills_ops::sha256_hex(markdown.as_bytes()),
            content: markdown,
            source_kind,
            source_ref,
            file_path: file_path.to_string_lossy().into_owned(),
            locally_edited,
            updated_at: now_ms(),
        };
        upsert_managed_skill(&store, &account, &record)?;
        let existing_binding = current.bindings.get(&resolved_id);
        let engines = existing_binding
            .map(|b| b.engines.clone())
            .unwrap_or_else(default_engines);
        let bots = existing_binding.map(|b| b.bots.clone()).unwrap_or_default();
        save_install_row(&store, &account, &resolved_id, true, &engines, &bots)?;
        sync_snapshot(&store, &account);
        Ok(record)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Deletes a Misty-managed skill from disk (`~/.misty/shared/skills/<slug>`) and SQLite.
#[tauri::command]
pub async fn skills_delete_managed<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    skill_id: String,
) -> Result<(), String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let id = skill_id.trim();
        if id.is_empty() {
            return Err("Missing skillId.".into());
        }
        if let Some(existing) = load_managed_skill_by_id(&store, &account, id)? {
            if let Ok(skills_root) = skills_ops::managed_skills_root() {
                skills_ops::remove_managed_skill_dir(&skills_root, &existing.slug);
            }
            delete_managed_skill_row(&store, &account, id)?;
            sync_snapshot(&store, &account);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Updates an imported managed skill (`local`, `npx`, or `repo`) from its recorded source.
/// Returns `status = "confirm_overwrite"` when `locally_edited` is true and `force` is false.
#[tauri::command]
pub async fn skills_update_from_source<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    skill_id: String,
    force: Option<bool>,
) -> Result<UpdateSkillResult, String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let store = state.environment.store();
    let existing = load_managed_skill_by_id(&store, &account, skill_id.trim())?
        .ok_or_else(|| "That managed skill was not found.".to_owned())?;
    if existing.source_ref.trim().is_empty() || existing.source_kind == "authored" {
        return Err(
            "Custom skills written in Misty have no external source to update from.".into(),
        );
    }
    if existing.locally_edited && !force.unwrap_or(false) {
        return Ok(UpdateSkillResult {
            status: "confirm_overwrite".into(),
            skill: Some(existing),
            message: Some(
                "You edited this skill locally. Updating from its source will replace your edits."
                    .into(),
            ),
        });
    }

    let fresh_candidates = match existing.source_kind.as_str() {
        "local" => {
            let source_ref = existing.source_ref.clone();
            tokio::task::spawn_blocking(move || {
                let canon = skills_ops::validate_local_skills_folder(&source_ref)?;
                skills_ops::scan_skills_directory(&canon)
            })
            .await
            .map_err(|e| e.to_string())??
        }
        "npx" => {
            let parsed = skills_ops::parse_npx_source(&existing.source_ref)?;
            match skills_ops::fetch_npx_skills(&parsed).await {
                Ok(found) if !found.is_empty() => found,
                Err(npx_err) => {
                    if let Some(github_url) = parsed.github_url.as_deref() {
                        let repo = fetch_github_repo_inner(github_url)
                            .await
                            .map_err(|_| npx_err)?;
                        skills_ops::skills_from_github_repo(&repo, parsed.skill_filter.as_deref())
                    } else {
                        return Err(npx_err);
                    }
                }
                Ok(_) => Vec::new(),
            }
        }
        "repo" => {
            let repo = fetch_github_repo_inner(&existing.source_ref).await?;
            skills_ops::skills_from_github_repo(&repo, None)
        }
        other => return Err(format!("Unsupported skill source kind: {other}")),
    };

    let matched = fresh_candidates
        .into_iter()
        .find(|item| item.slug == existing.slug || item.name.eq_ignore_ascii_case(&existing.name))
        .ok_or_else(|| {
            format!(
                "Could not find \"{}\" in {} anymore.",
                existing.name, existing.source_ref
            )
        })?;
    if matched.blocked {
        return Err(format!(
            "Update blocked by security scan: {}",
            matched.findings.join(" ")
        ));
    }
    if matched.sha256 == existing.sha256 && !existing.locally_edited {
        return Ok(UpdateSkillResult {
            status: "up_to_date".into(),
            skill: Some(existing),
            message: Some("Already up to date.".into()),
        });
    }

    tokio::task::spawn_blocking(move || {
        let skills_root = skills_ops::managed_skills_root()?;
        let slug = skills_ops::validate_skill_slug(&existing.slug)?;
        let file_path = skills_root.join(&slug).join("SKILL.md");
        skills_ops::write_atomic_private(&file_path, matched.content.as_bytes())?;
        let updated = ManagedSkillRecord {
            name: matched.name,
            description: matched.description,
            content: matched.content,
            sha256: matched.sha256,
            file_path: file_path.to_string_lossy().into_owned(),
            locally_edited: false,
            updated_at: now_ms(),
            ..existing
        };
        upsert_managed_skill(&store, &account, &updated)?;
        sync_snapshot(&store, &account);
        Ok(UpdateSkillResult {
            status: "updated".into(),
            skill: Some(updated),
            message: None,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Reads the full `SKILL.md` markdown content for a Hub skill (managed, GitHub repo, local CLI,
/// or linked project skill) so the Hub detail dialog can inspect and edit it.
#[tauri::command]
pub async fn skills_read_content<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    extension_id: String,
) -> Result<SkillContentView, String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let id = extension_id.trim();
        if id.is_empty() {
            return Err("Missing extensionId.".into());
        }
        if let Some(managed) = load_managed_skill_by_id(&store, &account, id)? {
            return Ok(SkillContentView {
                content: managed.content,
                editable: true,
                source_kind: managed.source_kind,
                source_ref: managed.source_ref,
                locally_edited: managed.locally_edited,
                file_path: managed.file_path,
            });
        }
        let hub = load_state(&store, &account)?;
        for repo in &hub.repos {
            let repo_url = repo["repoUrl"].as_str().unwrap_or("").to_owned();
            if let Some(exts) = repo["extensions"].as_array() {
                if let Some(ext) = exts
                    .iter()
                    .find(|e| e["id"].as_str() == Some(id) && e["kind"].as_str() == Some("skill"))
                {
                    if let Some(content) = ext["content"].as_str() {
                        return Ok(SkillContentView {
                            content: content.to_owned(),
                            editable: true,
                            source_kind: "repo".into(),
                            source_ref: repo_url,
                            locally_edited: false,
                            file_path: ext["path"].as_str().unwrap_or("").to_owned(),
                        });
                    }
                }
            }
        }
        if let Some(raw_local) = id.strip_prefix("local-skill:") {
            if let Ok(parts) = serde_json::from_str::<Vec<String>>(raw_local) {
                if let Some(path) = parts.get(1) {
                    let content =
                        skills_ops::read_verified_local_skill_file(path, &account, &store)?;
                    return Ok(SkillContentView {
                        content,
                        editable: false,
                        source_kind: "local-cli".into(),
                        source_ref: path.clone(),
                        locally_edited: false,
                        file_path: path.clone(),
                    });
                }
            }
        }
        if let Some(raw_project) = id.strip_prefix("project-skill:") {
            let content =
                skills_ops::read_verified_local_skill_file(raw_project, &account, &store)?;
            return Ok(SkillContentView {
                content,
                editable: false,
                source_kind: "project".into(),
                source_ref: raw_project.to_owned(),
                locally_edited: false,
                file_path: raw_project.to_owned(),
            });
        }
        Err("Could not load SKILL.md content for that skill.".into())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
#[path = "extension_repos_tests.rs"]
mod tests;

//! Disk mirror of Space Library artifacts inside a workspace folder (`<workspace>/.misty/artifacts/<slug>/index.md`).
//! Allows any CLI agent or external editor to read and edit Space artifacts with standard file tools
//! and sync changes back into the Space Library as versioned updates.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "artifact disk mirror performs explicit symlink_metadata, canonical containment, and O_NOFOLLOW checks on workspace mirror files"
)]

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use misty_office::notes::model::page::Page;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Artifact, Filter, Place, Source, Tags};
use crate::browser::app_windows::person_window;

const ARTIFACTS_SUBDIR: &str = ".misty/artifacts";
const MAX_MIRROR_BYTES: u64 = 10 * 1024 * 1024;
const MAX_ARTIFACTS_SYNC: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiskArtifactMeta {
    pub artifact_id: String,
    pub space_id: String,
    pub name: String,
    pub mime: String,
    #[serde(default)]
    pub doc_type: String,
    #[serde(default)]
    pub task_id: String,
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub parent_artifact_id: String,
    #[serde(default)]
    pub notebook_id: String,
    #[serde(default)]
    pub notebook: bool,
    pub version: u64,
    pub synced_sha256: String,
    pub slug: String,
    pub filename: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiskArtifactEntry {
    pub slug: String,
    pub artifact_id: Option<String>,
    pub name: String,
    pub doc_type: String,
    pub file_path: String,
    pub status: String, // "clean" | "modified" | "new"
    pub version: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiskSyncResult {
    pub mirror_dir: String,
    pub synced: Vec<DiskArtifactEntry>,
    pub skipped: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiskPushResult {
    pub pushed: Vec<DiskArtifactEntry>,
    pub errors: Vec<String>,
}

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn canonical_workspace(workspace_dir: &str) -> Result<PathBuf, String> {
    let trimmed = workspace_dir.trim();
    if trimmed.is_empty() {
        return Err("Pick a workspace folder first.".into());
    }
    let path = PathBuf::from(trimmed);
    let canon = std::fs::canonicalize(&path)
        .map_err(|_| "That workspace folder isn't available on this computer.".to_string())?;
    if !canon.is_dir() {
        return Err("That workspace path isn't a folder.".into());
    }
    Ok(canon)
}

fn ensure_safe_child(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    if relative.as_os_str().is_empty() || relative.components().next().is_none() {
        return Err("Unsafe artifact mirror path.".into());
    }
    for comp in relative.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return Err("Unsafe artifact mirror path.".into()),
        }
    }
    let mut cur = root.to_path_buf();
    for comp in relative.components() {
        cur.push(comp);
        if let Ok(meta) = std::fs::symlink_metadata(&cur) {
            if meta.file_type().is_symlink() {
                return Err("Refusing to follow symlink inside .misty/artifacts.".into());
            }
        }
    }
    Ok(cur)
}

fn verify_regular_file_inside(mirror_root: &Path, file_path: &Path) -> Result<PathBuf, String> {
    let root_meta = std::fs::symlink_metadata(mirror_root)
        .map_err(|_| "Artifact mirror folder is not available.".to_string())?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("Refusing to use symlinked .misty/artifacts folder.".into());
    }
    let canon_root = std::fs::canonicalize(mirror_root)
        .map_err(|_| "Artifact mirror folder could not be resolved.".to_string())?;
    let parent = file_path
        .parent()
        .ok_or_else(|| "Unsafe artifact mirror path.".to_string())?;
    let parent_meta = std::fs::symlink_metadata(parent)
        .map_err(|_| "Artifact folder is not available.".to_string())?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err("Refusing to follow symlinked artifact folder.".into());
    }
    let canon_parent = std::fs::canonicalize(parent)
        .map_err(|_| "Artifact folder could not be resolved.".to_string())?;
    if !canon_parent.starts_with(&canon_root) {
        return Err("Artifact folder escapes .misty/artifacts.".into());
    }
    let file_meta = std::fs::symlink_metadata(file_path)
        .map_err(|_| "Artifact file is not available.".to_string())?;
    if file_meta.file_type().is_symlink() || !file_meta.file_type().is_file() {
        return Err("Refusing to read symlink or non-regular file inside .misty/artifacts.".into());
    }
    let canon_file = std::fs::canonicalize(file_path)
        .map_err(|_| "Artifact file could not be resolved.".to_string())?;
    if !canon_file.starts_with(&canon_root) || canon_file.parent() != Some(canon_parent.as_path()) {
        return Err("Artifact file escapes .misty/artifacts.".into());
    }
    Ok(canon_file)
}

fn safe_read_regular_file(
    mirror_root: &Path,
    file_path: &Path,
    max_bytes: u64,
) -> Result<Vec<u8>, String> {
    let canon_file = verify_regular_file_inside(mirror_root, file_path)?;
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let file = opts
        .open(&canon_file)
        .map_err(|e| format!("could not open file ({e})"))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("could not inspect file ({e})"))?;
    if !meta.is_file() {
        return Err("Refusing to read non-regular file inside .misty/artifacts.".into());
    }
    if meta.len() > max_bytes {
        return Err("file exceeds 10 MB.".into());
    }
    use std::io::Read as _;
    let mut buf = Vec::new();
    file.take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("could not read file ({e})"))?;
    if (buf.len() as u64) > max_bytes {
        return Err("file exceeds 10 MB.".into());
    }
    Ok(buf)
}

fn resolve_git_common_dir(workspace: &Path) -> Option<PathBuf> {
    let dot_git = workspace.join(".git");
    let meta = std::fs::symlink_metadata(&dot_git).ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }
    if meta.is_dir() {
        return Some(dot_git);
    }
    if !meta.is_file() || meta.len() > 16 * 1024 {
        return None;
    }
    let content = std::fs::read_to_string(&dot_git).ok()?;
    let raw_gitdir = content
        .lines()
        .find_map(|line| line.trim().strip_prefix("gitdir:"))
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let gitdir_path = Path::new(raw_gitdir);
    let gitdir = if gitdir_path.is_absolute() {
        gitdir_path.to_path_buf()
    } else {
        workspace.join(gitdir_path)
    };
    let gitdir_canon = std::fs::canonicalize(&gitdir).ok()?;
    if !gitdir_canon.is_dir() {
        return None;
    }
    let commondir_file = gitdir_canon.join("commondir");
    if let Ok(cm) = std::fs::symlink_metadata(&commondir_file) {
        if !cm.file_type().is_symlink() && cm.is_file() && cm.len() <= 16 * 1024 {
            if let Ok(raw_common) = std::fs::read_to_string(&commondir_file) {
                let trimmed = raw_common.trim();
                if !trimmed.is_empty() {
                    let common_path = Path::new(trimmed);
                    let resolved = if common_path.is_absolute() {
                        common_path.to_path_buf()
                    } else {
                        gitdir_canon.join(common_path)
                    };
                    if let Ok(canon_common) = std::fs::canonicalize(&resolved) {
                        if canon_common.is_dir() {
                            return Some(canon_common);
                        }
                    }
                }
            }
        }
    }
    Some(gitdir_canon)
}

fn ensure_git_excluded(workspace: &Path) {
    let Some(git_dir) = resolve_git_common_dir(workspace) else {
        return;
    };
    let exclude = git_dir.join("info").join("exclude");
    if let Some(parent) = exclude.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(md) = std::fs::symlink_metadata(&exclude) {
        if md.file_type().is_symlink() {
            return;
        }
    }
    let existing = std::fs::read_to_string(&exclude).unwrap_or_default();
    if existing
        .lines()
        .any(|line| line.trim() == ".misty/artifacts/")
    {
        return;
    }
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(".misty/artifacts/\n");
    let _ = std::fs::write(&exclude, next);
}

fn is_page_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".page") || lower.ends_with(".notebook")
}

fn is_text_mirrorable(artifact: &Artifact) -> bool {
    if is_page_name(&artifact.name) {
        return true;
    }
    let lower = artifact.name.to_ascii_lowercase();
    if lower.ends_with(".md")
        || lower.ends_with(".markdown")
        || lower.ends_with(".txt")
        || lower.ends_with(".html")
        || lower.ends_with(".htm")
        || lower.ends_with(".json")
        || lower.ends_with(".yaml")
        || lower.ends_with(".yml")
        || lower.ends_with(".csv")
    {
        return true;
    }
    artifact.mime.starts_with("text/")
}

fn slug_for(artifact: &Artifact, used: &mut BTreeMap<String, usize>) -> String {
    let stem = artifact
        .name
        .strip_suffix(".page")
        .or_else(|| artifact.name.strip_suffix(".notebook"))
        .or_else(|| artifact.name.strip_suffix(".md"))
        .unwrap_or(&artifact.name);
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    let base = if slug.is_empty() {
        artifact.id.clone()
    } else if slug.len() > 64 {
        slug[..64].trim_end_matches('-').to_string()
    } else {
        slug
    };
    let count = used.entry(base.clone()).or_insert(0);
    *count += 1;
    if *count == 1 {
        base
    } else {
        let short_id: String = artifact.id.chars().rev().take(6).collect();
        format!("{base}-{short_id}")
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn artifact_to_markdown(
    artifact: &Artifact,
    bytes: &[u8],
    title_lookup: &BTreeMap<String, String>,
) -> Result<(String, Vec<u8>), String> {
    if is_page_name(&artifact.name) {
        let raw = std::str::from_utf8(bytes)
            .map_err(|_| format!("{} could not be read as UTF-8.", artifact.name))?;
        let page = Page::read(raw).map_err(|e| e.to_string())?;
        let md = page.markdown(&|id| title_lookup.get(id).cloned());
        return Ok(("index.md".to_string(), md.into_bytes()));
    }
    let filename = if artifact.name.to_ascii_lowercase().ends_with(".html")
        || artifact.name.to_ascii_lowercase().ends_with(".htm")
    {
        "index.html".to_string()
    } else {
        "index.md".to_string()
    };
    Ok((filename, bytes.to_vec()))
}

#[tauri::command]
pub async fn artifact_disk_sync(
    webview: tauri::Webview,
    space_id: String,
    workspace_dir: String,
    artifact_ids: Option<Vec<String>>,
) -> Result<DiskSyncResult, String> {
    person_window(&webview)?;
    if !safe_id(&space_id) {
        return Err("That Space isn't available.".into());
    }
    let workspace = canonical_workspace(&workspace_dir)?;
    ensure_git_excluded(&workspace);
    let mirror_root = ensure_safe_child(&workspace, Path::new(ARTIFACTS_SUBDIR))?;
    std::fs::create_dir_all(&mirror_root).map_err(|e| e.to_string())?;

    let server = crate::server_api::active()?;
    let all = super::list(&server, &space_id, &Filter::default()).await?;
    let title_lookup: BTreeMap<String, String> = all
        .iter()
        .map(|a| {
            let title = a
                .name
                .strip_suffix(".page")
                .or_else(|| a.name.strip_suffix(".notebook"))
                .unwrap_or(&a.name)
                .to_string();
            (a.id.clone(), title)
        })
        .collect();

    let requested: Option<std::collections::HashSet<String>> =
        artifact_ids.map(|ids| ids.into_iter().collect());

    let mut used_slugs = BTreeMap::new();
    let mut synced = Vec::new();
    let mut skipped = 0usize;

    let filtered = all.iter().filter(|artifact| {
        requested
            .as_ref()
            .is_none_or(|set| set.contains(&artifact.id))
    });

    for artifact in filtered.take(MAX_ARTIFACTS_SYNC) {
        if artifact.size > MAX_MIRROR_BYTES || !is_text_mirrorable(artifact) {
            skipped += 1;
            continue;
        }
        let slug = slug_for(artifact, &mut used_slugs);
        let bytes =
            match super::content(&server, &space_id, &artifact.id, None, MAX_MIRROR_BYTES).await {
                Ok(b) => b,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
        let (filename, content_bytes) = match artifact_to_markdown(artifact, &bytes, &title_lookup)
        {
            Ok(pair) => pair,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let folder = ensure_safe_child(&mirror_root, Path::new(&slug))?;
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let file_path = ensure_safe_child(&folder, Path::new(&filename))?;
        let meta_path = ensure_safe_child(&folder, Path::new("meta.json"))?;
        std::fs::write(&file_path, &content_bytes).map_err(|e| e.to_string())?;

        let meta = DiskArtifactMeta {
            artifact_id: artifact.id.clone(),
            space_id: space_id.clone(),
            name: artifact.name.clone(),
            mime: artifact.mime.clone(),
            doc_type: artifact.kept.doc_type.clone(),
            task_id: artifact.kept.task_id.clone(),
            thread_id: artifact.thread_id.clone(),
            parent_artifact_id: artifact.kept.parent_artifact_id.clone(),
            notebook_id: artifact.kept.notebook_id.clone(),
            notebook: artifact.kept.notebook,
            version: artifact.current_version,
            synced_sha256: sha256_hex(&content_bytes),
            slug: slug.clone(),
            filename: filename.clone(),
            updated_at: artifact.updated_at.clone(),
        };
        let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
        std::fs::write(&meta_path, meta_json).map_err(|e| e.to_string())?;

        synced.push(DiskArtifactEntry {
            slug,
            artifact_id: Some(artifact.id.clone()),
            name: artifact.name.clone(),
            doc_type: artifact.kept.doc_type.clone(),
            file_path: file_path.to_string_lossy().into_owned(),
            status: "clean".to_string(),
            version: artifact.current_version,
        });
    }

    Ok(DiskSyncResult {
        mirror_dir: mirror_root.to_string_lossy().into_owned(),
        synced,
        skipped,
    })
}

fn scan_mirror_entries(
    mirror_root: &Path,
    space_id: &str,
) -> Result<Vec<(DiskArtifactEntry, Option<DiskArtifactMeta>)>, String> {
    let root_meta = match std::fs::symlink_metadata(mirror_root) {
        Ok(md) => md,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("Refusing to read symlinked .misty/artifacts folder.".into());
    }
    let canon_root = std::fs::canonicalize(mirror_root).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    let read_dir = std::fs::read_dir(&canon_root).map_err(|e| e.to_string())?;
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(md) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if md.file_type().is_symlink() || !md.is_dir() {
            continue;
        }
        let Ok(canon_dir) = std::fs::canonicalize(&path) else {
            continue;
        };
        if !canon_dir.starts_with(&canon_root) {
            continue;
        }
        let slug = entry.file_name().to_string_lossy().into_owned();
        if slug.starts_with('.') {
            continue;
        }
        if ensure_safe_child(&canon_root, Path::new(&slug)).is_err() {
            continue;
        }
        let Ok(meta_path) = ensure_safe_child(&canon_dir, Path::new("meta.json")) else {
            continue;
        };
        let meta: Option<DiskArtifactMeta> = match std::fs::symlink_metadata(&meta_path) {
            Ok(meta_md) => {
                if meta_md.file_type().is_symlink() || !meta_md.file_type().is_file() {
                    continue;
                }
                let Ok(meta_bytes) =
                    safe_read_regular_file(&canon_root, &meta_path, MAX_MIRROR_BYTES)
                else {
                    continue;
                };
                let Ok(parsed) = serde_json::from_slice::<DiskArtifactMeta>(&meta_bytes) else {
                    continue;
                };
                Some(parsed)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => continue,
        };
        if let Some(ref m) = meta {
            if !safe_id(&m.artifact_id) || !safe_id(&m.space_id) {
                continue;
            }
            if !space_id.is_empty() && m.space_id != space_id {
                continue;
            }
            let Ok(file_path) = ensure_safe_child(&canon_dir, Path::new(&m.filename)) else {
                continue;
            };
            let Ok(current_bytes) =
                safe_read_regular_file(&canon_root, &file_path, MAX_MIRROR_BYTES)
            else {
                continue;
            };
            let status = if sha256_hex(&current_bytes) == m.synced_sha256 {
                "clean"
            } else {
                "modified"
            };
            entries.push((
                DiskArtifactEntry {
                    slug: slug.clone(),
                    artifact_id: Some(m.artifact_id.clone()),
                    name: m.name.clone(),
                    doc_type: m.doc_type.clone(),
                    file_path: file_path.to_string_lossy().into_owned(),
                    status: status.to_string(),
                    version: m.version,
                },
                Some(m.clone()),
            ));
        } else {
            let mut chosen: Option<PathBuf> = None;
            for candidate in ["index.md", "index.html"] {
                let Ok(candidate_path) = ensure_safe_child(&canon_dir, Path::new(candidate)) else {
                    continue;
                };
                if verify_regular_file_inside(&canon_root, &candidate_path).is_ok() {
                    chosen = Some(candidate_path);
                    break;
                }
            }
            let Some(file_path) = chosen else {
                continue;
            };
            let is_html = file_path.extension().and_then(|e| e.to_str()) == Some("html");
            let name = if is_html {
                format!("{slug}.html")
            } else {
                format!("{slug}.page")
            };
            entries.push((
                DiskArtifactEntry {
                    slug,
                    artifact_id: None,
                    name,
                    doc_type: String::new(),
                    file_path: file_path.to_string_lossy().into_owned(),
                    status: "new".to_string(),
                    version: 0,
                },
                None,
            ));
        }
    }
    entries.sort_by(|a, b| a.0.slug.cmp(&b.0.slug));
    Ok(entries)
}

#[tauri::command]
pub async fn artifact_disk_status(
    webview: tauri::Webview,
    space_id: String,
    workspace_dir: String,
) -> Result<Vec<DiskArtifactEntry>, String> {
    person_window(&webview)?;
    if !safe_id(&space_id) {
        return Err("That Space isn't available.".into());
    }
    let workspace = canonical_workspace(&workspace_dir)?;
    let mirror_root = ensure_safe_child(&workspace, Path::new(ARTIFACTS_SUBDIR))?;
    Ok(scan_mirror_entries(&mirror_root, &space_id)?
        .into_iter()
        .map(|(entry, _)| entry)
        .collect())
}

#[tauri::command]
pub async fn artifact_disk_push(
    webview: tauri::Webview,
    space_id: String,
    workspace_dir: String,
    slugs: Option<Vec<String>>,
    actor_kind: Option<String>,
    actor_agent_label: Option<String>,
    actor_conversation_id: Option<String>,
) -> Result<DiskPushResult, String> {
    person_window(&webview)?;
    if !safe_id(&space_id) {
        return Err("That Space isn't available.".into());
    }
    let workspace = canonical_workspace(&workspace_dir)?;
    let mirror_root = ensure_safe_child(&workspace, Path::new(ARTIFACTS_SUBDIR))?;
    let scanned = scan_mirror_entries(&mirror_root, &space_id)?;
    let filter: Option<std::collections::HashSet<String>> =
        slugs.map(|list| list.into_iter().collect());
    let server = crate::server_api::active()?;
    let actor = actor_kind
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("external");

    let mut pushed = Vec::new();
    let mut errors = Vec::new();

    for (entry, maybe_meta) in scanned {
        if entry.status == "clean" {
            continue;
        }
        if let Some(ref set) = filter {
            if !set.contains(&entry.slug) {
                continue;
            }
        }
        let slug_dir = match ensure_safe_child(&mirror_root, Path::new(&entry.slug)) {
            Ok(dir) => dir,
            Err(e) => {
                errors.push(format!("{}: {e}", entry.slug));
                continue;
            }
        };
        let file_path = if let Some(ref meta) = maybe_meta {
            if !safe_id(&meta.artifact_id) || !safe_id(&meta.space_id) {
                errors.push(format!("{}: invalid artifact metadata ID.", entry.slug));
                continue;
            }
            match ensure_safe_child(&slug_dir, Path::new(&meta.filename)) {
                Ok(path) => path,
                Err(e) => {
                    errors.push(format!("{}: {e}", entry.slug));
                    continue;
                }
            }
        } else {
            let fname = if entry.name.ends_with(".html") {
                "index.html"
            } else {
                "index.md"
            };
            match ensure_safe_child(&slug_dir, Path::new(fname)) {
                Ok(path) => path,
                Err(e) => {
                    errors.push(format!("{}: {e}", entry.slug));
                    continue;
                }
            }
        };
        let raw_bytes = match safe_read_regular_file(&mirror_root, &file_path, MAX_MIRROR_BYTES) {
            Ok(b) if !b.is_empty() && (b.len() as u64) <= MAX_MIRROR_BYTES => b,
            Ok(_) => {
                errors.push(format!("{}: file is empty or exceeds 10 MB.", entry.slug));
                continue;
            }
            Err(e) => {
                errors.push(format!("{}: {e}", entry.slug));
                continue;
            }
        };
        let new_hash = sha256_hex(&raw_bytes);

        if let Some(mut meta) = maybe_meta {
            let upload_bytes = if is_page_name(&meta.name) {
                let md = String::from_utf8_lossy(&raw_bytes).into_owned();
                let current_remote = super::content(
                    &server,
                    &space_id,
                    &meta.artifact_id,
                    None,
                    MAX_MIRROR_BYTES,
                )
                .await;
                let page_file = match current_remote
                    .ok()
                    .and_then(|b| String::from_utf8(b).ok())
                    .and_then(|s| Page::read(&s).ok())
                {
                    Some(page) => {
                        if let Err(e) = page.rewrite(&md) {
                            errors.push(format!("{}: {e}", entry.slug));
                            continue;
                        }
                        page.file()
                    }
                    None => {
                        let title = meta
                            .name
                            .strip_suffix(".page")
                            .or_else(|| meta.name.strip_suffix(".notebook"))
                            .unwrap_or(&meta.name);
                        Page::new(title, &md).file()
                    }
                };
                page_file.into_bytes()
            } else {
                raw_bytes.clone()
            };

            match super::add_version_with_actor(
                &server,
                &space_id,
                &meta.artifact_id,
                &Source::Bytes(Arc::new(upload_bytes)),
                Some(meta.version),
                Some(actor),
                actor_agent_label.as_deref(),
                actor_conversation_id.as_deref(),
            )
            .await
            {
                Ok(updated) => {
                    meta.version = updated.current_version;
                    meta.synced_sha256 = new_hash;
                    meta.updated_at = updated.updated_at.clone();
                    if let Ok(meta_path) = ensure_safe_child(&slug_dir, Path::new("meta.json")) {
                        if let Ok(text) = serde_json::to_string_pretty(&meta) {
                            let _ = std::fs::write(&meta_path, text);
                        }
                    }
                    pushed.push(DiskArtifactEntry {
                        slug: entry.slug,
                        artifact_id: Some(updated.id),
                        name: updated.name,
                        doc_type: updated.kept.doc_type,
                        file_path: entry.file_path,
                        status: "clean".to_string(),
                        version: updated.current_version,
                    });
                }
                Err(e) => errors.push(format!("{}: {e}", entry.slug)),
            }
        } else {
            let is_html = entry.name.ends_with(".html");
            let (mime, upload_bytes) = if is_html {
                ("text/html", raw_bytes.clone())
            } else {
                let md = String::from_utf8_lossy(&raw_bytes).into_owned();
                let title = entry.slug.replace('-', " ");
                (
                    "application/json",
                    Page::new(&title, &md).file().into_bytes(),
                )
            };
            let tags = Tags {
                path: "",
                place: Place {
                    shared: Some(false),
                    actor_kind: actor.to_string(),
                    actor_agent_label: actor_agent_label.clone().unwrap_or_default(),
                    actor_conversation_id: actor_conversation_id.clone().unwrap_or_default(),
                    ..Place::default()
                },
            };
            match super::create(
                &server,
                &space_id,
                &Source::Bytes(Arc::new(upload_bytes)),
                &entry.name,
                mime,
                &tags,
            )
            .await
            {
                Ok(created) => {
                    let meta = DiskArtifactMeta {
                        artifact_id: created.id.clone(),
                        space_id: space_id.clone(),
                        name: created.name.clone(),
                        mime: created.mime.clone(),
                        doc_type: created.kept.doc_type.clone(),
                        task_id: created.kept.task_id.clone(),
                        thread_id: created.thread_id.clone(),
                        parent_artifact_id: created.kept.parent_artifact_id.clone(),
                        notebook_id: created.kept.notebook_id.clone(),
                        notebook: created.kept.notebook,
                        version: created.current_version,
                        synced_sha256: new_hash,
                        slug: entry.slug.clone(),
                        filename: if is_html { "index.html" } else { "index.md" }.to_string(),
                        updated_at: created.updated_at.clone(),
                    };
                    if let Ok(meta_path) = ensure_safe_child(&slug_dir, Path::new("meta.json")) {
                        if let Ok(text) = serde_json::to_string_pretty(&meta) {
                            let _ = std::fs::write(&meta_path, text);
                        }
                    }
                    pushed.push(DiskArtifactEntry {
                        slug: entry.slug,
                        artifact_id: Some(created.id),
                        name: created.name,
                        doc_type: created.kept.doc_type,
                        file_path: entry.file_path,
                        status: "clean".to_string(),
                        version: created.current_version,
                    });
                }
                Err(e) => errors.push(format!("{}: {e}", entry.slug)),
            }
        }
    }

    Ok(DiskPushResult { pushed, errors })
}

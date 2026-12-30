use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use misty_core::files::fs;

use crate::agents::shared_folders::plain_path;

/// Canonical local roots for Claude Code (`~/.claude/projects`) and Codex (`~/.codex/sessions`),
/// strictly rooted in the signed-in OS user's home directory.
#[derive(Clone, Debug, Default)]
pub(crate) struct CliSessionRoots {
    pub claude_projects: Option<PathBuf>,
    pub codex_sessions: Option<PathBuf>,
}

/// Authorizes read access to the user's own local Claude Code and Codex session folders
/// and returns their canonical paths when present and safely contained inside the home folder.
pub(crate) fn cli_session_roots() -> CliSessionRoots {
    let Some(home) = dirs::home_dir() else {
        return CliSessionRoots::default();
    };
    let claude_dir = home.join(".claude");
    let codex_dir = home.join(".codex");
    misty_core::files::allow_engine_config_folder(&claude_dir);
    misty_core::files::allow_engine_config_file(&home, ".claude.json");
    misty_core::files::allow_engine_config_folder(&codex_dir);

    let home_real = fs::canonicalize(&home)
        .map(|p| plain_path(&p))
        .unwrap_or_else(|_| plain_path(&home));

    let resolve_root = |dir: PathBuf| -> Option<PathBuf> {
        let meta = fs::symlink_metadata(&dir).ok()?;
        if meta.file_type().is_symlink() {
            return None;
        }
        let real = fs::canonicalize(&dir).ok().map(|p| plain_path(&p))?;
        if !real.starts_with(&home_real) || !fs::is_dir(&real) {
            return None;
        }
        Some(real)
    };

    CliSessionRoots {
        claude_projects: resolve_root(claude_dir.join("projects")),
        codex_sessions: resolve_root(codex_dir.join("sessions")),
    }
}

/// Walks a canonical session root and collects `.jsonl` files while strictly refusing any symlink
/// or directory traversal that escapes `canonical_root`.
pub(crate) fn collect_jsonl_under_root(
    canonical_root: &Path,
    max_depth: usize,
    max_files: usize,
    skip_sidechains: bool,
) -> Vec<(SystemTime, PathBuf)> {
    let mut files = Vec::new();
    collect_jsonl_inner(
        canonical_root,
        canonical_root,
        max_depth,
        skip_sidechains,
        &mut files,
    );
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    files.truncate(max_files);
    files
}

fn collect_jsonl_inner(
    canonical_root: &Path,
    dir: &Path,
    depth: usize,
    skip_sidechains: bool,
    out: &mut Vec<(SystemTime, PathBuf)>,
) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(sym_meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        // Reject symlinks outright so crafted links inside CLI folders cannot escape the root.
        if sym_meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if sym_meta.is_dir() {
            if skip_sidechains && name.eq_ignore_ascii_case("subagents") {
                continue;
            }
            let Ok(real_dir) = fs::canonicalize(&path).map(|p| plain_path(&p)) else {
                continue;
            };
            if !real_dir.starts_with(canonical_root) {
                continue;
            }
            collect_jsonl_inner(canonical_root, &real_dir, depth - 1, skip_sidechains, out);
        } else if sym_meta.is_file()
            && path.extension().and_then(|ext| ext.to_str()) == Some("jsonl")
        {
            if skip_sidechains && name.starts_with("agent-") {
                continue;
            }
            let Ok(real_file) = fs::canonicalize(&path).map(|p| plain_path(&p)) else {
                continue;
            };
            if !real_file.starts_with(canonical_root) {
                continue;
            }
            let modified = sym_meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((modified, real_file));
        }
    }
}

/// Resolves a caller-supplied relative `.jsonl` path strictly inside `canonical_root`,
/// rejecting path traversal (`..`), absolute paths, control characters, and symlink escapes.
pub(crate) fn resolve_contained_jsonl(
    canonical_root: &Path,
    relative_path: &str,
) -> Result<PathBuf, String> {
    let trimmed = relative_path.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.chars().any(char::is_control)
        || trimmed.contains('\\')
    {
        return Err("Invalid session file path.".into());
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute() {
        return Err("Session file path must be relative.".into());
    }
    let mut normalized = PathBuf::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Session file path escapes its allowed folder.".into());
            }
        }
    }
    if normalized.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
        return Err("Only .jsonl session transcripts can be imported.".into());
    }
    // Check every path segment along the way so no intermediate symlink can redirect outside root.
    let mut cursor = canonical_root.to_path_buf();
    for component in normalized.components() {
        if let Component::Normal(part) = component {
            cursor.push(part);
            let meta = fs::symlink_metadata(&cursor)
                .map_err(|_| "That session file is no longer available.".to_owned())?;
            if meta.file_type().is_symlink() {
                return Err("Symlinked session files are not allowed.".into());
            }
        }
    }
    let real = fs::canonicalize(&cursor)
        .map(|p| plain_path(&p))
        .map_err(|_| "That session file is no longer available.".to_owned())?;
    if !real.starts_with(canonical_root) || !fs::is_file(&real) {
        return Err("Session file path escapes its allowed folder.".into());
    }
    Ok(real)
}

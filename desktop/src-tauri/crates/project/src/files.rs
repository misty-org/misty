use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Mutex;

use ignore::overrides::OverrideBuilder;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};

use crate::path::resolve_workspace_path;

pub const MAX_READ_BYTES: usize = 1024 * 1024;
pub const MAX_INDEX_ENTRIES: usize = 20_000;
pub const MAX_SEARCH_RESULTS: usize = 200;

static SAVES: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime_ms: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mutation_revision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFileContent {
    pub kind: String,
    pub text: Option<String>,
    pub size: u64,
    pub mtime_ms: i64,
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexEntry {
    pub rel: String,
    pub name: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectSearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub include: String,
    pub exclude: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSearchHit {
    pub path: String,
    pub line: usize,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<[usize; 2]>,
}

fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_os_junk(name: &str) -> bool {
    [".DS_Store", "Thumbs.db", "desktop.ini"]
        .iter()
        .any(|junk| name.eq_ignore_ascii_case(junk))
}

fn is_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "avif" | "svg")
    )
}

pub(crate) fn entry_revision(path: &Path, meta: &std::fs::Metadata) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(path.to_string_lossy().as_bytes());
    hasher.update(&[u8::from(meta.is_dir())]);
    hasher.update(&meta.len().to_le_bytes());
    hasher.update(&mtime_ms(meta).to_le_bytes());
    hasher.finalize().to_hex().to_string()
}

fn ignored_names<'a>(
    root: &Path,
    dir: &Path,
    names: impl Iterator<Item = &'a str>,
) -> HashSet<String> {
    let Ok(repo) = git2::Repository::discover(root) else {
        return HashSet::new();
    };
    let Some(workdir) = repo.workdir() else {
        return HashSet::new();
    };
    let Ok(workdir) = std::fs::canonicalize(workdir) else {
        return HashSet::new();
    };
    let mut ignored = HashSet::new();
    for name in names {
        let full = dir.join(name);
        if let Ok(rel) = full.strip_prefix(&workdir) {
            if repo.status_should_ignore(rel).unwrap_or(false) {
                ignored.insert(name.to_owned());
            }
        }
    }
    ignored
}

pub fn list_dir(root: &Path, relative: &str) -> Result<Vec<ProjectDirEntry>, String> {
    let dir = resolve_workspace_path(root, relative)?;
    let canonical_root = std::fs::canonicalize(root).map_err(|_| "Workspace folder not found.")?;
    let read = std::fs::read_dir(&dir)
        .map_err(|error| format!("Couldn't read {}: {error}", dir.display()))?;
    let mut raw: Vec<(String, std::fs::Metadata, std::path::PathBuf)> = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_os_junk(&name) || name.eq_ignore_ascii_case(".git") {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !(file_type.is_dir() || file_type.is_file()) {
            continue;
        }
        let path = entry.path();
        if let Ok(meta) = std::fs::metadata(&path) {
            raw.push((name, meta, path));
        }
    }
    let ignored = ignored_names(
        &canonical_root,
        &dir,
        raw.iter().map(|(name, _, _)| name.as_str()),
    );
    let mut out: Vec<ProjectDirEntry> = raw
        .into_iter()
        .map(|(name, meta, path)| {
            let is_dir = meta.is_dir();
            let rev = entry_revision(&path, &meta);
            let is_ignored = ignored.contains(&name);
            ProjectDirEntry {
                name,
                is_dir,
                size: meta.len(),
                mtime_ms: mtime_ms(&meta),
                ignored: is_ignored,
                mutation_revision: Some(rev),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

pub fn read_file(root: &Path, relative: &str) -> Result<ProjectFileContent, String> {
    let path = resolve_workspace_path(root, relative)?;
    let meta = std::fs::metadata(&path)
        .map_err(|error| format!("Couldn't read {}: {error}", path.display()))?;
    if !meta.is_file() {
        return Err("That path isn't a file.".into());
    }
    let size = meta.len();
    let mtime = mtime_ms(&meta);
    if is_image(&path) {
        return Ok(ProjectFileContent {
            kind: "image".into(),
            text: None,
            size,
            mtime_ms: mtime,
            truncated: false,
            revision: None,
        });
    }
    let file = std::fs::File::open(&path)
        .map_err(|error| format!("Couldn't open {}: {error}", path.display()))?;
    let mut buf = Vec::with_capacity((size as usize).min(MAX_READ_BYTES + 1));
    file.take((MAX_READ_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|error| format!("Couldn't read {}: {error}", path.display()))?;
    let truncated = buf.len() > MAX_READ_BYTES;
    if truncated {
        buf.truncate(MAX_READ_BYTES);
    }
    if buf.contains(&0) {
        return Ok(ProjectFileContent {
            kind: "binary".into(),
            text: None,
            size,
            mtime_ms: mtime,
            truncated,
            revision: None,
        });
    }
    match String::from_utf8(buf) {
        Ok(text) => {
            let revision = if truncated {
                None
            } else {
                Some(blake3::hash(text.as_bytes()).to_hex().to_string())
            };
            Ok(ProjectFileContent {
                kind: "text".into(),
                text: Some(text),
                size,
                mtime_ms: mtime,
                truncated,
                revision,
            })
        }
        Err(_) => Ok(ProjectFileContent {
            kind: "binary".into(),
            text: None,
            size,
            mtime_ms: mtime,
            truncated,
            revision: None,
        }),
    }
}

const CHANGED: &str =
    "This file changed on disk. Copy your edits or discard them and reopen the file.";
const INVALID: &str = "This workspace file is not editable.";

fn check_snapshot(path: &Path, expected: &str) -> Result<std::fs::Permissions, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|_| CHANGED)?;
    if !meta.is_file()
        || meta.permissions().readonly()
        || std::fs::canonicalize(path).ok().as_deref() != Some(path)
    {
        return Err(INVALID.into());
    }
    if meta.len() != expected.len() as u64 {
        return Err(CHANGED.into());
    }
    let mut actual = Vec::with_capacity(expected.len());
    std::fs::File::open(path)
        .map_err(|_| INVALID)?
        .take((MAX_READ_BYTES + 1) as u64)
        .read_to_end(&mut actual)
        .map_err(|_| INVALID)?;
    if actual != expected.as_bytes() {
        return Err(CHANGED.into());
    }
    Ok(meta.permissions())
}

pub fn write_file(
    root: &Path,
    relative: &str,
    expected: Option<&str>,
    content: &str,
) -> Result<String, String> {
    let _guard = SAVES.lock().unwrap_or_else(|e| e.into_inner());
    let path = resolve_workspace_path(root, relative)?;
    if content.len() > MAX_READ_BYTES || content.contains('\0') || is_image(&path) {
        return Err(INVALID.into());
    }
    let permissions = match expected {
        Some(prev) => {
            if prev.len() > MAX_READ_BYTES || prev.contains('\0') {
                return Err(INVALID.into());
            }
            Some(check_snapshot(&path, prev)?)
        }
        None => std::fs::symlink_metadata(&path).ok().map(|m| m.permissions()),
    };
    if let Some(prev) = expected {
        if prev == content {
            return Ok(blake3::hash(content.as_bytes()).to_hex().to_string());
        }
    }
    let folder = path.parent().ok_or(INVALID)?;
    let temp = folder.join(format!(".misty-{}.tmp", uuid::Uuid::new_v4().simple()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut staged = options
        .open(&temp)
        .map_err(|_| "Couldn't stage this file.")?;
    let outcome = (|| -> Result<(), String> {
        staged
            .write_all(content.as_bytes())
            .and_then(|()| staged.sync_all())
            .map_err(|_| "Couldn't save the complete file.")?;
        drop(staged);
        if let Some(perms) = permissions {
            #[cfg(unix)]
            let perms = {
                use std::os::unix::fs::PermissionsExt;
                std::fs::Permissions::from_mode(perms.mode() & 0o777)
            };
            std::fs::set_permissions(&temp, perms).map_err(|_| INVALID)?;
        }
        if let Some(prev) = expected {
            check_snapshot(&path, prev)?;
        }
        std::fs::rename(&temp, &path).map_err(|_| "Couldn't replace this file.".into())
    })();
    if outcome.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    outcome?;
    Ok(blake3::hash(content.as_bytes()).to_hex().to_string())
}

pub fn create_file(root: &Path, relative: &str, content: &str) -> Result<(), String> {
    let path = resolve_workspace_path(root, relative)?;
    if path.exists() {
        return Err("A file with that name already exists.".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Couldn't create folder: {e}"))?;
    }
    std::fs::write(&path, content).map_err(|e| format!("Couldn't create file: {e}"))
}

pub fn create_folder(root: &Path, relative: &str) -> Result<(), String> {
    let path = resolve_workspace_path(root, relative)?;
    if path.exists() {
        return Err("A folder with that name already exists.".into());
    }
    std::fs::create_dir_all(&path).map_err(|e| format!("Couldn't create folder: {e}"))
}

pub fn rename_entry(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let src = resolve_workspace_path(root, from)?;
    let dst = resolve_workspace_path(root, to)?;
    if !src.exists() {
        return Err("That path no longer exists.".into());
    }
    if dst.exists() {
        return Err("The destination already exists.".into());
    }
    std::fs::rename(&src, &dst).map_err(|e| format!("Couldn't rename: {e}"))
}

pub fn delete_entry(root: &Path, relative: &str) -> Result<(), String> {
    let canonical_root = std::fs::canonicalize(root).map_err(|_| "Workspace folder not found.")?;
    let target = resolve_workspace_path(root, relative)?;
    if target == canonical_root {
        return Err("Can't delete the workspace folder itself.".into());
    }
    if target.is_dir() {
        std::fs::remove_dir_all(&target).map_err(|e| format!("Couldn't delete folder: {e}"))
    } else {
        std::fs::remove_file(&target).map_err(|e| format!("Couldn't delete file: {e}"))
    }
}

pub fn index_files(root: &Path) -> Result<Vec<ProjectIndexEntry>, String> {
    let canonical_root = std::fs::canonicalize(root).map_err(|_| "Workspace folder not found.")?;
    let mut entries = Vec::new();
    let walker = WalkBuilder::new(&canonical_root)
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !(name.eq_ignore_ascii_case(".git")
                || name == "node_modules"
                || name == "target"
                || is_os_junk(&name))
        })
        .build();
    for item in walker.flatten() {
        if item.depth() == 0 {
            continue;
        }
        let Ok(rel) = item.path().strip_prefix(&canonical_root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let name = item.file_name().to_string_lossy().to_string();
        let is_dir = item.file_type().is_some_and(|ft| ft.is_dir());
        entries.push(ProjectIndexEntry {
            rel: rel_str,
            name,
            is_dir,
        });
        if entries.len() >= MAX_INDEX_ENTRIES {
            break;
        }
    }
    Ok(entries)
}

fn pattern_list(list: &str) -> impl Iterator<Item = &str> {
    let mut escaped = false;
    list.split(move |ch: char| {
        let split = ch == ',' && !escaped;
        escaped = ch == '\\' && !escaped;
        split
    })
    .map(str::trim)
    .filter(|entry| !entry.is_empty())
}

pub fn search_text(
    root: &Path,
    query: &str,
    options: ProjectSearchOptions,
) -> Result<Vec<ProjectSearchHit>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    if query.len() > 2048 || options.include.len() > 512 || options.exclude.len() > 512 {
        return Err("Shorten the search or file filters.".into());
    }
    let mut pat = if options.regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    if options.whole_word {
        pat = format!(r"\b(?:{pat})\b");
    }
    let expression = regex::RegexBuilder::new(&pat)
        .case_insensitive(!options.case_sensitive)
        .size_limit(1024 * 1024)
        .dfa_size_limit(1024 * 1024)
        .build()
        .map_err(|_| "Check your search expression.")?;
    if expression.is_match("") {
        return Err("Use a search expression that matches some text.".into());
    }
    let canonical_root = std::fs::canonicalize(root).map_err(|_| "Workspace folder not found.")?;
    let mut filters = OverrideBuilder::new(&canonical_root);
    for (list, exclude) in [(&options.include, false), (&options.exclude, true)] {
        for item in pattern_list(list) {
            if item.starts_with(['!', '#']) {
                return Err("Enter file globs without ! or # prefixes.".into());
            }
            let glob = if exclude {
                format!("!{item}")
            } else {
                item.to_owned()
            };
            filters
                .add(&glob)
                .map_err(|_| "Check your include and exclude filters.")?;
        }
    }
    let filters = filters.build().map_err(|_| "Check your file filters.")?;
    let mut hits = Vec::new();
    for entry in index_files(&canonical_root)? {
        if entry.is_dir || filters.matched(Path::new(&entry.rel), false).is_ignore() {
            continue;
        }
        let Ok(file) = read_file(&canonical_root, &entry.rel) else {
            continue;
        };
        let Some(content) = file.text.filter(|_| !file.truncated) else {
            continue;
        };
        for (index, line) in content.lines().enumerate() {
            if let Some(found) = expression.find(line) {
                let prefix = &line[..found.start()];
                let start = prefix.char_indices().rev().nth(38).map_or(0, |(i, _)| i);
                let text: String = line[start..].chars().take(220).collect();
                let offset = line[start..found.start()].encode_utf16().count();
                let end = (offset + found.as_str().encode_utf16().count())
                    .min(text.encode_utf16().count());
                hits.push(ProjectSearchHit {
                    path: entry.rel.clone(),
                    line: index + 1,
                    text,
                    column: Some(prefix.encode_utf16().count() + 1),
                    highlight: Some([offset, end]),
                });
                if hits.len() >= MAX_SEARCH_RESULTS {
                    return Ok(hits);
                }
            }
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_checks_expected_snapshot_and_searches() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "src/app.ts", "const hello = 'world';\n").unwrap();
        let read = read_file(dir.path(), "src/app.ts").unwrap();
        assert_eq!(read.text.as_deref(), Some("const hello = 'world';\n"));
        assert!(write_file(dir.path(), "src/app.ts", Some("wrong"), "next").is_err());
        write_file(
            dir.path(),
            "src/app.ts",
            Some("const hello = 'world';\n"),
            "const hello = 'misty';\n",
        )
        .unwrap();
        let hits = search_text(dir.path(), "misty", ProjectSearchOptions::default()).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "src/app.ts");
        assert_eq!(hits[0].line, 1);
    }
}

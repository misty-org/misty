//! Budgeted traversal adapted from T3 AgentSessionScanner.ts. Read only the
//! named provider stores, never an arbitrary file from the renderer.
use super::*;
use std::{fs, io::Read};

const LIMIT: u64 = 32 * 1024 * 1024;
const BUDGET: u64 = 64 * 1024 * 1024;
const MAX_RESULTS: usize = 50;
const MAX_FILES: usize = 5000;
const MAX_VISITS: usize = MAX_FILES * 4;

fn plain(path: &Path) -> bool {
    path.is_absolute()
        && fs::canonicalize(path).is_ok_and(|p| crate::project::workspace_spelling(&p) == path)
}
fn collect(dir: &Path, depth: usize, remaining: &mut usize, files: &mut Vec<(u64, PathBuf)>) {
    if depth > 6 || *remaining == 0 || !plain(dir) {
        return;
    }
    let Ok(items) = fs::read_dir(dir) else { return };
    for item in items {
        if *remaining == 0 || files.len() >= MAX_FILES {
            break;
        }
        *remaining -= 1;
        let Ok(item) = item else { continue };
        let Ok(kind) = item.file_type() else { continue };
        if kind.is_dir() {
            collect(&item.path(), depth + 1, remaining, files);
        } else if kind.is_file() && item.path().extension().is_some_and(|e| e == "jsonl") {
            let Some(date) = item
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            else {
                continue;
            };
            files.push((date.as_millis() as u64, item.path()));
        }
    }
}

pub(super) fn contents(path: &Path, budget: &mut u64) -> Option<String> {
    let before = fs::symlink_metadata(path).ok()?;
    if !before.is_file() || before.len() == 0 || before.len() > LIMIT.min(*budget) || !plain(path) {
        return None;
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let f = options.open(path).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() != before.len() || !plain(path) {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.nlink() != 1 || m.dev() != before.dev() || m.ino() != before.ino() {
            return None;
        }
    }
    *budget -= m.len();
    let mut raw = String::new();
    (&f).take(m.len() + 1).read_to_string(&mut raw).ok()?;
    if raw.len() as u64 != m.len() || f.metadata().ok()?.modified().ok()? != m.modified().ok()? {
        return None;
    }
    Some(raw)
}

pub(super) fn scan(
    scope: &Scope,
    server: &str,
    selection: Option<(String, String)>,
    roots: [(&str, PathBuf); 3],
) -> ResultSet {
    let mut result = ResultSet::default();
    for (engine, root) in roots {
        if selection.as_ref().is_some_and(|s| s.0 != engine) {
            continue;
        }
        let mut files = Vec::new();
        let mut remaining = MAX_VISITS;
        collect(&root, 0, &mut remaining, &mut files);
        files.sort_unstable_by(|a, b| b.cmp(a));
        let mut budget = BUDGET;
        for (modified_ms, path) in files {
            if budget == 0 {
                break;
            }
            let Some(raw) = contents(&path, &mut budget) else {
                continue;
            };
            let Some(id) = scope.receipt(server, engine, &path, &raw) else {
                continue;
            };
            if selection.as_ref().is_some_and(|s| s.1 != id) {
                continue;
            }
            let Some(messages) = transcript::messages(engine, Path::new(&scope.folder), &raw)
            else {
                continue;
            };
            let cursor = cursor::from_source(&root, engine, &scope.folder, &path, &raw);
            if selection.is_some() {
                result.cursor = cursor.filter(|_| cursor::default_provider(engine));
                let title = messages
                    .iter()
                    .find(|m| m.role == "user")
                    .map(|m| m.text.chars().take(80).map(|c| {
                        if c.is_control() || c.is_whitespace() || matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {' '} else {c}
                    }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|s|!s.is_empty())
                    .unwrap_or_else(|| format!("{engine} session"));
                result.selected = Some(ImportedNativeSession {
                    engine: engine.into(),
                    id,
                    title,
                    messages,
                    can_resume: result.cursor.is_some(),
                });
                return result;
            }
            result.rows.push(DiscoveredNativeSession {
                engine: engine.into(),
                title: format!("{engine} · {} messages", messages.len()),
                modified_ms,
                bound: None,
                native_id: cursor.map(|c| c.id),
                id,
            });
        }
    }
    result
        .rows
        .sort_by_key(|row| std::cmp::Reverse(row.modified_ms));
    result.rows.truncate(MAX_RESULTS);
    result
}

//! The notes an agent keeps for one workspace, and the project's instruction files, for the Memory pane beside a chat.

use super::*;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceNote {
    pub id: String,
    pub path: String,
    pub content: String,
    /// Written by the agent. Anything else belongs to the project.
    pub saved: bool,
    /// A file of the agent's own, which the person can change here.
    pub editable: bool,
    /// When it was last written, in milliseconds.
    pub at: Option<i64>,
    /// The agent wrote a note of the same name in another workspace too.
    pub elsewhere: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceNotes {
    pub notes: Vec<WorkspaceNote>,
    pub errors: Vec<String>,
}

/// The folders an agent keeps its notes for `folder` in.
#[allow(
    clippy::disallowed_methods,
    reason = "reads the engine's own memory in place, wherever the engine keeps it"
)]
fn note_folders(engine: &str, folder: &Path) -> Vec<PathBuf> {
    match engine {
        "claude" => claude_memory_dir(folder).into_iter().collect(),
        "grok" => {
            let (Some(home), Some(slug)) = (home_dir(), grok_slug(folder)) else {
                return Vec::new();
            };
            let Ok(entries) = std::fs::read_dir(home.join(".grok/memory-v2/workspaces")) else {
                return Vec::new();
            };
            entries
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .filter(|entry| {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    name == slug || name.starts_with(&format!("{slug}-"))
                })
                .map(|entry| entry.path().join("topics"))
                .collect()
        }
        _ => Vec::new(),
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "looks in the engine's own memory folders for a note of the same name"
)]
fn is_elsewhere(path: &Path, own: &Path) -> bool {
    let (Some(name), Some(projects)) = (path.file_name(), own.parent().and_then(Path::parent))
    else {
        return false;
    };
    if name == "MEMORY.md" {
        return false;
    }
    std::fs::read_dir(projects).is_ok_and(|entries| {
        entries
            .flatten()
            .map(|entry| entry.path().join("memory"))
            .any(|dir| dir != own && dir.join(name).is_file())
    })
}

fn short_path(path: &Path) -> String {
    match home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads when the engine wrote its own note"
)]
fn written_at(path: &Path) -> Option<i64> {
    let written = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = written.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

pub(crate) fn workspace_notes(engine: &str, folder: &Path) -> WorkspaceNotes {
    let mut found = MemoryNotes::default();
    let mut seen = BTreeSet::new();
    let folders = note_folders(engine, folder);
    for own in &folders {
        add_markdown_tree(own, "agent", &mut found, &mut seen);
    }
    if engine == "codex" {
        codex_notes(&mut found);
        // Codex keeps the notes of all its folders together. Each says which one it is about.
        let here = folder.to_string_lossy();
        found.notes.retain(|note| note.content.contains(here.as_ref()));
    }
    let saved = found.notes.len();
    project_instructions(Some(folder), &mut found, &mut seen);
    let notes = found
        .notes
        .into_iter()
        .enumerate()
        .map(|(at, note)| {
            let path = note.id.strip_prefix("file:").map(PathBuf::from);
            WorkspaceNote {
                saved: at < saved,
                editable: at < saved && path.is_some(),
                at: path.as_deref().and_then(written_at),
                elsewhere: engine == "claude"
                    && at < saved
                    && path.as_deref().is_some_and(|path| {
                        folders.iter().any(|own| is_elsewhere(path, own))
                    }),
                path: path.as_deref().map(short_path).unwrap_or(note.title),
                id: note.id,
                content: note.content,
            }
        })
        .collect();
    WorkspaceNotes {
        notes,
        errors: found.errors,
    }
}

/// The file of one of the agent's own notes. Nothing outside its folders can be named, and no link is followed.
#[allow(
    clippy::disallowed_methods,
    reason = "checks that a note is really in the engine's own memory folder"
)]
fn own_note(engine: &str, folder: &Path, id: &str) -> Result<PathBuf, String> {
    let gone = || "That note is gone.".to_string();
    let path = PathBuf::from(id.strip_prefix("file:").ok_or_else(gone)?);
    let parent = path
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        .ok_or_else(gone)?;
    let is_note = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("md"));
    let inside = note_folders(engine, folder)
        .iter()
        .filter_map(|own| own.canonicalize().ok())
        .any(|own| parent.starts_with(own));
    let linked = std::fs::symlink_metadata(&path).is_ok_and(|found| !found.is_file());
    let name = path.file_name().filter(|_| is_note && inside && !linked);
    Ok(parent.join(name.ok_or_else(gone)?))
}

/// Writes a note back. `was` is what it said when it was read, or nothing to put a deleted one back.
#[allow(
    clippy::disallowed_methods,
    reason = "reads the engine's own note before replacing it"
)]
pub(crate) fn write_note(
    engine: &str,
    folder: &Path,
    id: &str,
    content: &str,
    was: Option<&str>,
) -> Result<(), String> {
    if content.len() as u64 > MAX_NOTE_BYTES {
        return Err("That note is too long.".into());
    }
    let path = own_note(engine, folder, id)?;
    let now = std::fs::read_to_string(&path).ok();
    if now.as_deref() != was {
        return Err("The agent changed this note in the meantime. It has been read again.".into());
    }
    crate::config::support::atomic_write(&path, content)
}

#[allow(
    clippy::disallowed_methods,
    reason = "removes the engine's own note when the person asks to"
)]
pub(crate) fn delete_note(engine: &str, folder: &Path, id: &str) -> Result<(), String> {
    let path = own_note(engine, folder, id)?;
    std::fs::remove_file(path).map_err(|_| "Couldn't delete the note.".to_string())
}

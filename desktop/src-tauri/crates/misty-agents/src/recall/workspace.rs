//! The notes an agent keeps for one workspace, and the project's instruction files, for a chat's Memory window.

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
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceNotes {
    pub notes: Vec<WorkspaceNote>,
    pub errors: Vec<String>,
}

/// Whether a chat without a project works in `folder`. It is that chat's alone, so nothing later would read its notes.
fn is_a_chats_own(folder: &Path) -> bool {
    let Some(misty) = misty_core::files::paths::misty_home_dir() else {
        return false;
    };
    let real = |path: &Path| {
        misty_core::files::resolve_real_path(path).unwrap_or_else(|_| path.to_path_buf())
    };
    let folder = real(folder);
    ["chats", "runs", "threads"]
        .iter()
        .any(|name| folder.starts_with(real(&misty.join(name))))
}

/// The folder Misty keeps an agent's notes for a project in. Claude Code has one of its own, and a chat without a
/// project has none.
pub fn kept_by_misty(engine: &str, folder: &Path) -> Option<PathBuf> {
    let kind = crate::engine::EngineKind::from_id(engine)
        .filter(|kind| {
            !matches!(
                *kind,
                crate::engine::EngineKind::Claude | crate::engine::EngineKind::ACP
            )
        })
        .filter(|_| !is_a_chats_own(folder))?;
    Some(
        crate::engine::memory_folder::root()
            .join(project_name(folder))
            .join(kind.id()),
    )
}

fn notes_folder(engine: &str, folder: &Path) -> Option<PathBuf> {
    match engine {
        "claude" => claude_memory_dir(folder),
        _ => kept_by_misty(engine, folder),
    }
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

pub fn workspace_notes(engine: &str, folder: &Path) -> WorkspaceNotes {
    let mut found = MemoryNotes::default();
    let mut seen = BTreeSet::new();
    if let Some(own) = notes_folder(engine, folder) {
        add_markdown_tree(&own, "agent", &mut found, &mut seen);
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
    let inside = notes_folder(engine, folder)
        .and_then(|own| own.canonicalize().ok())
        .is_some_and(|own| parent.starts_with(own));
    let linked = std::fs::symlink_metadata(&path).is_ok_and(|found| !found.is_file());
    let name = path.file_name().filter(|_| is_note && inside && !linked);
    Ok(parent.join(name.ok_or_else(gone)?))
}

/// Writes a note back with `save`. `was` is what it said when it was read, or nothing to put a deleted one back.
#[allow(
    clippy::disallowed_methods,
    reason = "reads the engine's own note before replacing it"
)]
pub fn write_note(
    engine: &str,
    folder: &Path,
    id: &str,
    content: &str,
    was: Option<&str>,
    save: impl FnOnce(&Path, &str) -> Result<(), String>,
) -> Result<(), String> {
    if content.len() as u64 > MAX_NOTE_BYTES {
        return Err("That note is too long.".into());
    }
    let path = own_note(engine, folder, id)?;
    let now = std::fs::read_to_string(&path).ok();
    if now.as_deref() != was {
        return Err("The agent changed this note in the meantime. It has been read again.".into());
    }
    save(&path, content)
}

#[allow(
    clippy::disallowed_methods,
    reason = "removes the engine's own note when the person asks to"
)]
pub fn delete_note(engine: &str, folder: &Path, id: &str) -> Result<(), String> {
    let path = own_note(engine, folder, id)?;
    std::fs::remove_file(path).map_err(|_| "Couldn't delete the note.".to_string())
}

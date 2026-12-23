//! What files were before a run on this computer touched them, so its edits can be reviewed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Runtime, Webview};

use super::turn_rewind::{self, finish_record};
use super::turn_snapshots::{self as snapshots, Record};

const MOST_PATHS: usize = 2_000;
const MOST_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum Before {
    Text {
        text: String,
    },
    /// The file wasn't there.
    Absent,
    /// It was there, but it isn't text, is very large, or git ignores it.
    Unknown,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct FileBefore {
    pub path: String,
    #[serde(flatten)]
    pub before: Before,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFiles {
    pub folder: String,
    pub files: Vec<FileBefore>,
    /// Every file that is different since the run began. Only known once it ended.
    pub changed: Vec<String>,
}

fn git_text(error: git2::Error) -> String {
    error.message().to_owned()
}

fn tree<'a>(repository: &'a git2::Repository, id: &str) -> Result<git2::Tree<'a>, String> {
    repository
        .find_tree(git2::Oid::from_str(id).map_err(git_text)?)
        .map_err(git_text)
}

fn before(repository: &git2::Repository, tree: &git2::Tree, path: &str) -> Before {
    let relative = Path::new(path);
    let Ok(entry) = tree.get_path(relative) else {
        // A file the snapshot leaves out looks like one that wasn't there.
        let left_out = repository.is_path_ignored(relative).unwrap_or(true)
            || repository
                .workdir()
                .and_then(|folder| ::files::fs::symlink_metadata(folder.join(relative)).ok())
                .is_some_and(|meta| !meta.is_file() || meta.len() > MOST_BYTES as u64);
        return if left_out {
            Before::Unknown
        } else {
            Before::Absent
        };
    };
    // A link's content is only where it points.
    if entry.filemode() == 0o120000 {
        return Before::Unknown;
    }
    let Ok(blob) = repository.find_blob(entry.id()) else {
        return Before::Unknown;
    };
    match std::str::from_utf8(blob.content()) {
        Ok(text) if text.len() <= MOST_BYTES && !text.contains('\0') => Before::Text {
            text: text.to_owned(),
        },
        _ => Before::Unknown,
    }
}

fn changed(repository: &git2::Repository, record: &Record) -> Result<Vec<String>, String> {
    let (Some(before), Some(after)) = (&record.before, &record.after) else {
        return Ok(Vec::new());
    };
    let diff = repository
        .diff_tree_to_tree(
            Some(&tree(repository, before)?),
            Some(&tree(repository, after)?),
            None,
        )
        .map_err(git_text)?;
    let paths: BTreeSet<String> = diff
        .deltas()
        .flat_map(|delta| [delta.old_file().path_bytes(), delta.new_file().path_bytes()])
        .flatten()
        .filter_map(|path| String::from_utf8(path.to_vec()).ok())
        .collect();
    Ok(paths.into_iter().take(MOST_PATHS).collect())
}

fn run_files(
    root: &Path,
    account: &str,
    run_id: &str,
    paths: &[String],
    ended: bool,
) -> Result<Option<RunFiles>, String> {
    let owned = |record: &Record| record.account == account && record.before.is_some();
    let Some(mut record) = snapshots::read_record(root, run_id).filter(owned) else {
        return Ok(None);
    };
    if ended && record.after.is_none() {
        // The page can hear that a run ended before its last snapshot is taken.
        finish_record(root, run_id);
        record = snapshots::read_record(root, run_id).unwrap_or(record);
    }
    let folder = PathBuf::from(&record.folder);
    ::files::check(&folder, ::files::Access::Read).map_err(|error| error.to_string())?;
    let repository = snapshots::repository(root, &folder)?;
    let start = tree(&repository, record.before.as_deref().unwrap_or_default())?;
    let files = paths
        .iter()
        .take(MOST_PATHS)
        .filter(|path| {
            Path::new(path)
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
        })
        .map(|path| FileBefore {
            before: before(&repository, &start, path),
            path: path.clone(),
        })
        .collect();
    let changed = if ended {
        changed(&repository, &record)?
    } else {
        Vec::new()
    };
    Ok(Some(RunFiles {
        folder: record.folder,
        files,
        changed,
    }))
}

/// The run's folder, the text of `paths` before it began, and what it left different. `None` when
/// this computer has no snapshot of the run.
#[tauri::command]
pub async fn agent_run_file_versions<R: Runtime>(
    app: AppHandle<R>,
    webview: Webview<R>,
    run_id: String,
    paths: Vec<String>,
    ended: bool,
) -> Result<Option<RunFiles>, String> {
    crate::project::person_window(&webview)?;
    let account = crate::agents::connected_apps::window_account(webview.label());
    let Some(root) = turn_rewind::root(&app) else {
        return Ok(None);
    };
    tokio::task::spawn_blocking(move || run_files(&root, &account, &run_id, &paths, ended))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_shows_what_its_files_were_and_what_it_changed() {
        let root = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        std::fs::write(at(".gitignore"), "local.txt\n").unwrap();
        std::fs::write(at("local.txt"), "mine").unwrap();
        std::fs::write(at("a.txt"), "one\n").unwrap();
        std::fs::write(at("gone.txt"), "here\n").unwrap();
        std::fs::write(at("picture"), [0, 159, 146, 150]).unwrap();
        turn_rewind::begin_record(
            root.path(),
            "run".into(),
            "me".into(),
            "chat".into(),
            folder.path(),
        );
        std::fs::write(at("a.txt"), "two\n").unwrap();
        std::fs::write(at("new.txt"), "new\n").unwrap();
        std::fs::remove_file(at("gone.txt")).unwrap();

        let paths = [
            "a.txt",
            "new.txt",
            "gone.txt",
            "local.txt",
            "picture",
            "../out",
        ]
        .map(String::from);
        let ask = |account: &str, ended| run_files(root.path(), account, "run", &paths, ended);
        let during = ask("me", false).unwrap().unwrap();
        assert!(during.changed.is_empty());
        let states: Vec<&Before> = during.files.iter().map(|file| &file.before).collect();
        let text = |text: &str| Before::Text { text: text.into() };
        assert_eq!(
            states,
            [
                &text("one\n"),
                &Before::Absent,
                &text("here\n"),
                &Before::Unknown,
                &Before::Unknown,
            ]
        );

        // Asking right after the end doesn't wait for anyone else to note it.
        let ended = ask("me", true).unwrap().unwrap();
        assert_eq!(ended.changed, ["a.txt", "gone.txt", "new.txt"]);
        assert!(ask("someone else", true).unwrap().is_none());
        assert!(run_files(root.path(), "me", "other", &paths, true)
            .unwrap()
            .is_none());
    }
}

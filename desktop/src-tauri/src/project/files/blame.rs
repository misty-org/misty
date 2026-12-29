// Read-only, focused-line history for the desktop status bar. Never run a
// checkout's Git executable, hooks, or external diff commands.
use super::{blocking, linked_path, person_window, read_file_blocking, MAX_READ_BYTES};
use git2::{Commit, Repository};
use serde::Serialize;
use std::path::Path;
use tauri::Manager;

#[derive(Serialize)]
pub struct Change {
    path: String,
    before: Option<String>,
    after: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum LineBlame {
    Modified,
    Commit {
        oid: String,
        author: String,
        time: i64,
        summary: String,
        change: Option<Change>,
    },
}

fn snapshot(repo: &Repository, commit: &Commit, relative: &Path) -> Option<String> {
    let entry = commit.tree().ok()?.get_path(relative).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    if blob.is_binary() || blob.size() > MAX_READ_BYTES {
        return None;
    }
    std::str::from_utf8(blob.content()).ok().map(str::to_owned)
}

fn change(repo: &Repository, commit: &Commit, relative: &Path) -> Option<Change> {
    let after = snapshot(repo, commit, relative)?;
    let before = if commit.parent_count() == 0 {
        None
    } else {
        let parent = commit.parent(0).ok()?;
        if parent.tree().ok()?.get_path(relative).is_ok() {
            Some(snapshot(repo, &parent, relative)?)
        } else {
            None
        }
    };
    Some(Change {
        path: relative.to_string_lossy().into_owned(),
        before,
        after,
    })
}

fn lookup(root: &Path, file: &Path, text: &[u8], line: usize, details: bool) -> Option<LineBlame> {
    let relative = file.strip_prefix(root).ok()?;
    let repo = Repository::open(root).ok()?;
    if misty_core::files::fs::canonicalize(repo.workdir()?).ok()? != root {
        return None;
    }
    let base = repo.blame_file(relative, None).ok()?;
    let working = base.blame_buffer(text).ok()?;
    let oid = working.get_line(line)?.final_commit_id();
    if oid.is_zero() {
        return Some(LineBlame::Modified);
    }
    let commit = repo.find_commit(oid).ok()?;
    let author = commit.author();
    Some(LineBlame::Commit {
        oid: oid.to_string(),
        author: author
            .name()
            .unwrap_or("Unknown author")
            .chars()
            .take(100)
            .collect(),
        time: author.when().seconds(),
        summary: commit.summary().unwrap_or("").chars().take(300).collect(),
        change: if details {
            change(&repo, &commit, relative)
        } else {
            None
        },
    })
}

#[tauri::command]
pub async fn project_line_blame<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    path: String,
    line: usize,
    details: bool,
) -> Result<Option<LineBlame>, String> {
    person_window(&webview)?;
    if crate::agents::run_control::windows::account_of_window(webview.label())
        .is_some_and(|id| !id.is_empty() && id != account)
    {
        return Err("This file belongs to a different account.".into());
    }
    let file = linked_path(&app, &account, &path).await?;
    let store = app
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    blocking(move || {
        if line == 0 || line > MAX_READ_BYTES {
            return Ok(None);
        }
        let content = read_file_blocking(&file)?;
        let Some(text) = content.text.filter(|_| !content.truncated) else {
            return Ok(None);
        };
        // Never follow a parent repository or .git redirect outside the approved project.
        for root in file.ancestors().skip(1) {
            if !crate::engines::store::is_linked(&store, &account, root)? {
                break;
            }
            let git = root.join(".git");
            if !misty_core::files::fs::exists(&git) {
                continue;
            }
            if !git.is_dir()
                || misty_core::files::fs::canonicalize(&git).ok().as_ref() != Some(&git)
                || misty_core::files::fs::exists(git.join("objects/info/alternates"))
                || misty_core::files::fs::exists(git.join("commondir"))
            {
                return Ok(None);
            }
            return Ok(lookup(root, &file, text.as_bytes(), line, details));
        }
        Ok(None)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn working_changes_do_not_inherit_the_old_author() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let repo = Repository::init(&root).unwrap();
        let file = root.join("demo.txt");
        let mut tree = repo.treebuilder(None).unwrap();
        tree.insert("demo.txt", repo.blob(b"first\nsecond\n").unwrap(), 0o100644)
            .unwrap();
        let author = git2::Signature::now("Sky", "test@example.invalid").unwrap();
        let oid = repo
            .commit(
                Some("HEAD"),
                &author,
                &author,
                "Initial",
                &repo.find_tree(tree.write().unwrap()).unwrap(),
                &[],
            )
            .unwrap();
        let text = b"first\nchanged\n";
        assert!(matches!(
            lookup(&root, &file, text, 2, false),
            Some(LineBlame::Modified)
        ));
        assert!(matches!(
            lookup(&root, &file, text, 1, false),
            Some(LineBlame::Commit { change: None, .. })
        ));
        let Some(LineBlame::Commit {
            oid: found,
            change: Some(change),
            ..
        }) = lookup(&root, &file, text, 1, true)
        else {
            panic!("No commit");
        };
        assert_eq!(found, oid.to_string());
        assert_eq!(change.after, "first\nsecond\n");
        assert_eq!(change.before, None);
    }
}

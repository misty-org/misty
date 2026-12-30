// Live access is narrower than opening a known path in the regular Files pane.
// A turn item is provider data, not a grant to read another linked directory.
use super::{plain, progress, read_json, turns_dir, ChatChanges, TurnRecord, TURN};
use crate::engines::{chat_folder, store};
use crate::project::files::{read_file_blocking, FileContent};
use misty_core::storage::store::Store;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkingFileRequest {
    account: String,
    run_id: String,
    path: String,
    open: bool,
}

#[derive(Serialize)]
pub(super) struct WorkingFile {
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<FileContent>,
}

fn exact_file(root: &Path, path: &Path) -> bool {
    if !root.is_absolute() || !path.starts_with(root) || !misty_core::files::fs::is_file(path) {
        return false;
    }
    let Ok(real) = misty_core::files::fs::canonicalize(path) else {
        return false;
    };
    #[cfg(windows)]
    return dunce::simplified(&real) == dunce::simplified(path);
    #[cfg(not(windows))]
    return real == path;
}

pub(super) fn resolve(
    db: &Store,
    conversation: &str,
    account: &str,
    changes: &ChatChanges,
    turn: u64,
    request: WorkingFileRequest,
) -> Option<WorkingFile> {
    if account.is_empty()
        || account != request.account
        || request.run_id.is_empty()
        || turn == 0
        || turn > changes.current
        || request.path.is_empty()
        || request.path.chars().any(char::is_control)
    {
        return None;
    }
    let mut turns = changes.turns.iter().filter(|t| t.run_id == request.run_id);
    if turns.next()?.n != turn || turns.next().is_some() {
        return None;
    }
    // Include loans when counting matches. A relative path occurring in both
    // a loan and the chat must never fall through to either copy.
    let mut matches = changes
        .places
        .iter()
        .flat_map(|place| place.files.iter().map(move |file| (place, file)))
        .filter(|(_, file)| file.relative == request.path || file.path == request.path);
    let (place, file) = matches.next()?;
    if matches.next().is_some()
        || place.kind != "chat"
        || file.deleted
        || file.binary
        || file.large
        || file.after.is_none()
        || file.relative.split('/').any(|part| {
            matches!(part, "" | "." | "..")
                || part.eq_ignore_ascii_case(".git")
                || part.contains([':', '\\'])
                || part.chars().any(char::is_control)
        })
    {
        return None;
    }

    // Do not create a missing folder or adopt an older working directory.
    let root = chat_folder::thread_folder(db, conversation).ok()?;
    let path = root.join(plain(&file.relative)?);
    let dir = turns_dir(db, conversation).ok()?;
    let record: TurnRecord = read_json(&dir.join(turn.to_string()).join(TURN));
    if record.account != account
        || record.n != turn
        || record.run_id != request.run_id
        || record.ended_ms == 0
        || record.folder != place.root
        || root.to_str()? != place.root
        || path.to_str()? != file.path
        || !exact_file(&root, &path)
        || !store::is_linked(db, account, &path).ok()?
    {
        return None;
    }
    let content = read_file_blocking(&path).ok()?;
    if content.kind != "text"
        || content.truncated
        || content.text.is_none()
        || !exact_file(&root, &path)
        || progress(&dir).current < turn
        || chat_folder::thread_folder(db, conversation).ok()? != root
    {
        return None;
    }
    Some(WorkingFile {
        path: file.path.clone(),
        content: request.open.then_some(content),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::thread_turns::{
        file_change, write_json, PlaceChanges, Progress, TurnScope, STATE,
    };

    struct Fixture {
        _dir: tempfile::TempDir,
        db: Store,
        changes: ChatChanges,
        path: std::path::PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let db = Store::at(temp.path().canonicalize().unwrap().join("misty/misty.db"));
            let dir = turns_dir(&db, "thread").unwrap();
            let root = chat_folder::thread_folder(&db, "thread").unwrap();
            let path = root.join("src/a.rs");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "working").unwrap();
            write_json(
                &dir.join(STATE),
                &Progress {
                    current: 1,
                    last: 1,
                },
            )
            .unwrap();
            write_json(
                &dir.join("1").join(TURN),
                &TurnRecord {
                    folder: root.to_string_lossy().into_owned(),
                    account: "person".into(),
                    run_id: "run".into(),
                    n: 1,
                    ended_ms: 1,
                    ..TurnRecord::default()
                },
            )
            .unwrap();
            let changes = ChatChanges {
                current: 1,
                turns: vec![TurnScope {
                    n: 1,
                    run_id: "run".into(),
                    files: 1,
                }],
                places: vec![PlaceChanges {
                    kind: "chat",
                    root: root.to_string_lossy().into_owned(),
                    files: vec![file_change(
                        &path,
                        "src/a.rs".into(),
                        None,
                        Some(b"recorded".to_vec()),
                    )
                    .unwrap()],
                }],
                large: false,
                working_file: None,
            };
            Self {
                _dir: temp,
                db,
                changes,
                path,
            }
        }
        fn check(&self, path: &str, open: bool) -> Option<WorkingFile> {
            resolve(
                &self.db,
                "thread",
                "person",
                &self.changes,
                1,
                WorkingFileRequest {
                    path: path.into(),
                    account: "person".into(),
                    run_id: "run".into(),
                    open,
                },
            )
        }
    }

    #[test]
    fn only_an_explicit_open_returns_the_live_contents() {
        let f = Fixture::new();
        assert!(f.check("src/a.rs", false).unwrap().content.is_none());
        let live = f
            .check(f.path.to_str().unwrap(), true)
            .unwrap()
            .content
            .unwrap();
        assert_eq!(live.text.as_deref(), Some("working"));
        assert_eq!(
            f.changes.places[0].files[0].after.as_deref(),
            Some("recorded")
        );
        for path in ["a.rs", "src/../src/a.rs", "/other/src/a.rs"] {
            assert!(f.check(path, true).is_none());
        }
        std::fs::remove_file(f.path.clone()).unwrap();
        assert!(f.check("src/a.rs", true).is_none());
    }

    #[test]
    fn ignores_loans_ambiguous_results_and_reused_slots() {
        let mut f = Fixture::new();
        f.changes.places.push(PlaceChanges {
            kind: "lent",
            root: "/other".to_owned(),
            files: vec![file_change(
                Path::new("/other/src/a.rs"),
                "src/a.rs".into(),
                None,
                Some(b"other".to_vec()),
            )
            .unwrap()],
        });
        assert!(f.check("src/a.rs", true).is_none());
        assert!(f.check("/other/src/a.rs", true).is_none());
        f.changes.places.pop();
        let entry = turns_dir(&f.db, "thread").unwrap().join("1").join(TURN);
        let mut record: TurnRecord = read_json(&entry);
        record.account = "other".into();
        write_json(&entry, &record).unwrap();
        assert!(f.check("src/a.rs", true).is_none());
        record.account = "person".into();
        record.run_id = "other".into();
        write_json(&entry, &record).unwrap();
        assert!(f.check("src/a.rs", true).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_even_to_another_linked_chat() {
        let f = Fixture::new();
        let other = chat_folder::thread_folder(&f.db, "other").unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("a.rs"), "other").unwrap();
        std::fs::remove_file(&f.path).unwrap();
        std::os::unix::fs::symlink(other.join("a.rs"), &f.path).unwrap();
        assert!(f.check("src/a.rs", true).is_none());
    }
}

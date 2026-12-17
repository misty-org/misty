//! Adapted from Orca's file-stat-signature, windows-entry-name and
//! destination-serialized-local-rename (MIT, Lovecast Inc.). One renderer
//! request can mutate only reviewed entries below a linked checkout.
mod duplicate;
mod move_batch;
mod move_entry;
mod review;
mod trash_recovery;
use super::{blocking, move_to_trash, workspace_save};
use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;
use crate::engines::store;
use crate::project::{workspace_folder, workspace_spelling};
use ::files::{
    disk::{checked::CheckedDir, place::rename_new},
    Access,
};
use std::{
    ffi::OsStr,
    fs::Metadata,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use tauri::Manager;
use trash_recovery::Owner;

const CHANGED: &str = "The item changed. Refresh the file tree and try again.";
const INVALID: &str = "Choose a file or folder inside this workspace.";
const PROTECTED: &str = "A linked project or nested repository cannot be moved from here.";

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Mutation {
    CreateFile {
        relative: String,
    },
    CreateFolder {
        relative: String,
    },
    Rename {
        relative: String,
        name: String,
        expected: String,
    },
    UndoCreate {
        relative: String,
        expected: String,
        directory: bool,
    },
    Duplicate {
        relative: String,
        expected: String,
    },
    Move {
        items: Vec<MoveSource>,
        destination: String,
        #[serde(rename = "destinationExpected")]
        destination_expected: Option<String>,
    },
    RestoreTrash {
        relative: String,
        receipt: String,
    },
    RedoTrash {
        relative: String,
        expected: String,
        receipt: String,
    },
    Trash {
        relative: String,
        expected: String,
    },
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveSource {
    relative: String,
    expected: String,
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum MutationResult {
    Single(Option<String>),
    Moved {
        revisions: Vec<Option<String>>,
        error: Option<String>,
    },
}

// Orca compares device, inode, length and full precision mtime and ctime.
// Keep those integers in Rust. Tie the revision to the reviewed entry path.
pub(super) fn revision(path: &Path, m: &Metadata) -> Option<String> {
    if !(m.is_file() || m.is_dir()) {
        return None;
    }
    let mut key = blake3::Hasher::new();
    key.update(workspace_spelling(path).as_os_str().as_encoded_bytes());
    key.update(&[u8::from(m.is_dir())]);
    key.update(&m.len().to_le_bytes());
    key.update(
        &m.modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos()
            .to_le_bytes(),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        key.update(&m.dev().to_le_bytes());
        key.update(&m.ino().to_le_bytes());
        key.update(&m.ctime().to_le_bytes());
        key.update(&m.ctime_nsec().to_le_bytes());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        key.update(&m.file_attributes().to_le_bytes());
        key.update(&m.creation_time().to_le_bytes());
    }
    Some(key.finalize().to_hex().to_string())
}

fn windows_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_lowercase();
    let number = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"));
    !name.ends_with(['.', ' '])
        && !name.contains(['<', '>', '"', '|', '?', '*'])
        && !matches!(
            stem.as_str(),
            "con" | "prn" | "aux" | "nul" | "conin$" | "conout$" | "clock$"
        )
        && !number.is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
}

fn is_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

fn part(name: &str) -> Result<&OsStr, String> {
    if name.trim().is_empty()
        || matches!(name, "." | "..")
        || name.eq_ignore_ascii_case(".git")
        || name.contains(['/', '\\', ':'])
        || name.chars().any(|c| c.is_control() || is_format_char(c))
        || (cfg!(windows) && !windows_name(name))
    {
        return Err(INVALID.into());
    }
    Ok(OsStr::new(name))
}

fn failure(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::AlreadyExists => "An item with that name already exists.".into(),
        std::io::ErrorKind::NotFound => CHANGED.into(),
        _ => "Couldn't change this item. Check its name and folder permissions.".into(),
    }
}

#[cfg(test)]
fn change(
    root: &Path,
    request: &Mutation,
    links: &[PathBuf],
    trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Option<String>, String> {
    change_as(
        Owner {
            window: "test",
            account: "owner",
        },
        root,
        request,
        links,
        &|| true,
        trash,
    )
}

fn change_as(
    owner: Owner<'_>,
    root: &Path,
    request: &Mutation,
    links: &[PathBuf],
    authorized: &dyn Fn() -> bool,
    trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Option<String>, String> {
    let relative = match request {
        Mutation::Move { .. } => return Err(INVALID.into()),
        Mutation::RestoreTrash { relative, .. }
        | Mutation::RedoTrash { relative, .. }
        | Mutation::CreateFile { relative }
        | Mutation::CreateFolder { relative }
        | Mutation::UndoCreate { relative, .. }
        | Mutation::Duplicate { relative, .. }
        | Mutation::Trash { relative, .. }
        | Mutation::Rename { relative, .. } => relative,
    };
    let mut parts = relative.split('/');
    let name = part(parts.next_back().ok_or(INVALID)?)?;
    let mut parent = CheckedDir::open(root, Access::Write).map_err(failure)?;
    if workspace_spelling(parent.path()) != workspace_spelling(root) {
        return Err(INVALID.into());
    }
    for segment in parts {
        parent = parent
            .child(part(segment)?, Access::Write)
            .map_err(failure)?;
    }
    // Only a post-write receipt can authorize a later inverse. A failed
    // post-write stat must never turn a successful mutation into a retry.
    let receipt = |name: &OsStr| {
        let meta = parent.metadata(name).ok()?;
        revision(&parent.path().join(name), &meta)
    };
    let expected = match request {
        Mutation::Move { .. } => return Err(INVALID.into()),
        Mutation::RestoreTrash { receipt, .. } => {
            review::target(&parent.path().join(name), links)?;
            let folder = relative.rsplit_once('/').map_or("", |(dir, _)| dir);
            let checked = review::directory(root, folder, links)?;
            return trash_recovery::restore(owner, &checked, name, relative, receipt, authorized);
        }
        Mutation::CreateFile { .. } => {
            let created = parent.create_file(name).map_err(failure)?;
            let token = created
                .metadata()
                .ok()
                .and_then(|m| revision(&parent.path().join(name), &m));
            return Ok(token);
        }
        Mutation::CreateFolder { .. } => {
            parent.create_dir(name).map_err(failure)?;
            return Ok(receipt(name));
        }
        Mutation::UndoCreate { expected, .. }
        | Mutation::Duplicate { expected, .. }
        | Mutation::Rename { expected, .. }
        | Mutation::RedoTrash { expected, .. }
        | Mutation::Trash { expected, .. } => expected,
    };
    let path = parent.path().join(name);
    let meta = parent.metadata(name).map_err(failure)?;
    if revision(&path, &meta).as_ref() != Some(expected) {
        return Err(CHANGED.into());
    }
    if matches!(request, Mutation::Duplicate { .. }) {
        return duplicate::duplicate(root, &parent, name, expected, relative, links, authorized)
            .map(|_| None);
    }
    if let Mutation::UndoCreate { directory, .. } = request {
        if *directory != meta.is_dir() || (!*directory && meta.len() != 0) {
            return Err(CHANGED.into());
        }
    }
    if meta.is_dir() {
        if links.iter().any(|link| review::within(link, &path)) {
            return Err(PROTECTED.into());
        }
        let child = parent.child(name, Access::Write).map_err(failure)?;
        if matches!(request, Mutation::UndoCreate { .. })
            && !child.read_dir().map_err(failure)?.is_empty()
        {
            return Err(CHANGED.into());
        }
        let mut budget = 50_000;
        review::check_no_git(&child, 0, &mut budget)?;
    }
    match request {
        Mutation::Rename { name: to, .. } => {
            let to = part(to)?;
            if name == to {
                return Ok(None);
            }
            review::target(&parent.path().join(to), links)?;
            rename_new(&parent, name, &parent, to).map_err(failure)?;
            Ok(receipt(to))
        }
        Mutation::UndoCreate { .. } | Mutation::Trash { .. } | Mutation::RedoTrash { .. } => {
            let snapshot = (meta.is_file() && !matches!(request, Mutation::UndoCreate { .. }))
                .then(|| {
                    let folder = relative.rsplit_once('/').map_or("", |(dir, _)| dir);
                    review::directory(root, folder, links).ok()?;
                    review::target(&path, links).ok()?;
                    trash_recovery::capture(owner, &parent, name, relative, expected)
                })
                .flatten();
            let previous = if let Mutation::RedoTrash { receipt, .. } = request {
                snapshot.as_ref().ok_or(CHANGED)?.check_redo(receipt)?;
                Some(receipt.as_str())
            } else {
                None
            };
            // The platform Trash API needs a path. Recheck it immediately
            // before handing off. Never fall back to permanent deletion.
            ::files::check(&path, Access::Write).map_err(failure)?;
            let canonical = ::files::fs::canonicalize(&path).map_err(failure)?;
            if !authorized()
                || workspace_spelling(&canonical) != workspace_spelling(&path)
                || revision(&path, &parent.metadata(name).map_err(failure)?).as_ref()
                    != Some(expected)
            {
                return Err(CHANGED.into());
            }
            trash(&path)?;
            Ok(snapshot.and_then(|s| s.remember(previous)))
        }
        _ => unreachable!(),
    }
}

#[tauri::command]
pub async fn project_workspace_mutate<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    workspace_root: String,
    request: Mutation,
) -> Result<MutationResult, String> {
    let root = workspace_folder(&webview, &account, &workspace_root).await?;
    let db = webview
        .app_handle()
        .state::<MistyRuntime>()
        .environment
        .store();
    let label = webview.label().to_owned();
    blocking(move || {
        let _guard = workspace_save::SAVES.lock().map_err(|_| CHANGED)?;
        let moves = matches!(
            &request,
            Mutation::Rename { .. }
                | Mutation::UndoCreate { .. }
                | Mutation::Trash { .. }
                | Mutation::RestoreTrash { .. }
                | Mutation::RedoTrash { .. }
                | Mutation::Move { .. }
        );
        if moves && workspace_save::another_dirty_window(&label, &account) {
            return Err("Save edits in your other Misty window before moving files.".into());
        }
        let track_links = moves || matches!(&request, Mutation::Duplicate { .. });
        let mut links = if track_links {
            store::all_folders(&db)?
        } else {
            vec![]
        };
        links.sort_unstable();
        let connection = db.connect().map_err(|_| INVALID)?;
        if account_of_window(&label).as_deref() != Some(account.as_str())
            || !store::in_linked_project(&connection, &account, &root)?
        {
            return Err(INVALID.into());
        }
        let authorized = || {
            account_of_window(&label).as_deref() == Some(account.as_str())
                && store::in_linked_project(&connection, &account, &root).unwrap_or(false)
                && (!moves || !workspace_save::another_dirty_window(&label, &account))
                && (!track_links
                    || store::all_folders(&db).is_ok_and(|mut fresh| {
                        fresh.sort_unstable();
                        fresh == links
                    }))
        };
        if let Mutation::Move {
            items,
            destination,
            destination_expected,
        } = &request
        {
            return move_batch::apply(
                &root,
                items,
                destination,
                destination_expected.as_deref(),
                &links,
                authorized,
            );
        }
        change_as(
            Owner {
                account: &account,
                window: &label,
            },
            &root,
            &request,
            &links,
            &authorized,
            |path| move_to_trash(path).map_err(|_| "Couldn't move this item to the Trash.".into()),
        )
        .map(MutationResult::Single)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn undo_create_never_trashes_contents_or_accepts_a_stale_receipt() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let never = |_: &Path| -> Result<(), String> { panic!("unexpected Trash") };
        let file = Mutation::CreateFile {
            relative: "file".into(),
        };
        let token = change(&root, &file, &[], never).unwrap().unwrap();
        let undo = |expected| Mutation::UndoCreate {
            relative: "file".into(),
            expected,
            directory: false,
        };
        change(&root, &undo(token.clone()), &[], |path| {
            assert_eq!(path, root.join("file"));
            Ok(())
        })
        .unwrap();
        fs::write(root.join("file"), "keep").unwrap();
        assert!(change(&root, &undo(token), &[], never).is_err());
        let latest = |item: &str| {
            revision(&root.join(item), &fs::metadata(root.join(item)).unwrap()).unwrap()
        };
        assert!(change(&root, &undo(latest("file")), &[], never).is_err());
        fs::create_dir(root.join("folder")).unwrap();
        fs::write(root.join("folder/.hidden"), "keep").unwrap();
        let dir = Mutation::UndoCreate {
            relative: "folder".into(),
            expected: latest("folder"),
            directory: true,
        };
        assert!(change(&root, &dir, &[], never).is_err());
        let moved = Mutation::Rename {
            relative: "file".into(),
            name: "moved".into(),
            expected: latest("file"),
        };
        assert_eq!(
            change(&root, &moved, &[], never).unwrap().unwrap(),
            latest("moved")
        );
    }

    #[test]
    fn no_substitution_traversal_or_overwrite() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let refuse = |_: &Path| -> Result<(), String> { panic!("unexpected Trash request") };
        let create = |relative: &str| {
            change(
                &root,
                &Mutation::CreateFile {
                    relative: relative.into(),
                },
                &[],
                refuse,
            )
        };
        for path in [
            "",
            ".",
            "..",
            "../outside",
            "/absolute",
            "C:other",
            "a\\b",
            ".git/config",
            "dir//x",
            "dir/../x",
            "dir/.GiT",
            "dir/./x",
        ] {
            assert!(create(path).is_err(), "{path}");
        }
        for name in ["nul", "AUX.TXT", "CONIN$", "com9.foo", "lpt¹", "ambiguous."] {
            assert!(!windows_name(name), "{name}");
        }
        assert!(windows_name("compact.md"));
        let dir = root.join("src");
        change(
            &root,
            &Mutation::CreateFolder {
                relative: "src".into(),
            },
            &[],
            refuse,
        )
        .unwrap();
        create("src/file").unwrap();
        let file = dir.join("file");
        let version = || revision(&file, &fs::metadata(&file).unwrap()).unwrap();
        let rename = |expected: String, name: &str| {
            change(
                &root,
                &Mutation::Rename {
                    relative: "src/file".into(),
                    name: name.into(),
                    expected,
                },
                &[],
                refuse,
            )
        };
        let old = version();
        fs::write(&file, "uncommitted").unwrap();
        assert!(rename(old, "new").is_err());
        assert!(create("src/file").is_err());
        assert!(rename(version(), "../elsewhere").is_err());
        assert!(rename(version(), ".git").is_err());
        create("src/busy").unwrap();
        assert!(rename(version(), "busy").is_err());
        assert_eq!(fs::read_to_string(dir.join("busy")).unwrap(), "");
        let trash = Mutation::Trash {
            relative: "src/file".into(),
            expected: version(),
        };
        change(&root, &trash, &[], |path| {
            assert_eq!(path, file);
            Ok(())
        })
        .unwrap();
        rename(version(), "moved").unwrap();
        assert!(change(&root, &trash, &[], refuse).is_err());
        assert_eq!(
            fs::read_to_string(dir.join("moved")).unwrap(),
            "uncommitted"
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&dir, root.join("alias")).unwrap();
            assert!(create("alias/through").is_err());
            assert!(!dir.join("through").exists());
        }
        let folder = Mutation::Rename {
            relative: "src".into(),
            name: "lib".into(),
            expected: revision(&dir, &fs::metadata(&dir).unwrap()).unwrap(),
        };
        change(&root, &folder, &[], refuse).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("lib/moved")).unwrap(),
            "uncommitted"
        );
        let dir = root.join("lib");
        let trash_dir = || Mutation::Trash {
            relative: "lib".into(),
            expected: revision(&dir, &fs::metadata(&dir).unwrap()).unwrap(),
        };
        assert!(change(&root, &trash_dir(), &[dir.join("linked")], refuse).is_err());
        fs::create_dir(dir.join(".git")).unwrap();
        assert!(change(&root, &trash_dir(), &[], refuse).is_err());
    }

    #[test]
    fn rename_rejects_bidi_nested_git_and_reconstituting_linked_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let refuse = |_: &Path| -> Result<(), String> { Err("unexpected trash".into()) };
        assert!(part("bad\u{202e}txt").is_err());

        let nested = root.join("outer/inner/.git");
        fs::create_dir_all(&nested).unwrap();
        let outer = root.join("outer");
        let outer_rev = revision(&outer, &fs::metadata(&outer).unwrap()).unwrap();
        assert!(change(
            &root,
            &Mutation::Rename {
                relative: "outer".into(),
                name: "outer2".into(),
                expected: outer_rev,
            },
            &[],
            refuse,
        )
        .is_err());

        let plain = root.join("plain");
        fs::create_dir(&plain).unwrap();
        let plain_rev = revision(&plain, &fs::metadata(&plain).unwrap()).unwrap();
        let missing_link = root.join("linked_missing");
        assert!(change(
            &root,
            &Mutation::Rename {
                relative: "plain".into(),
                name: "linked_missing".into(),
                expected: plain_rev,
            },
            &[missing_link],
            refuse,
        )
        .is_err());
    }

    #[test]
    fn trash_recovery_caps_per_window_and_account_without_evicting_others() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let file_a = root.join("a.txt");
        fs::write(&file_a, "from-window-a").unwrap();
        let rev_a = revision(&file_a, &fs::metadata(&file_a).unwrap()).unwrap();
        let owner_a = Owner {
            window: "win-a-cap",
            account: "acc-a",
        };
        let owner_b = Owner {
            window: "win-b-cap",
            account: "acc-b",
        };
        let token_a = change_as(
            owner_a,
            &root,
            &Mutation::Trash {
                relative: "a.txt".into(),
                expected: rev_a,
            },
            &[],
            &|| true,
            |p| {
                fs::remove_file(p).unwrap();
                Ok(())
            },
        )
        .unwrap()
        .unwrap();

        for i in 0..55 {
            let name = format!("b_{i}.txt");
            let p = root.join(&name);
            fs::write(&p, format!("b-{i}")).unwrap();
            let rev = revision(&p, &fs::metadata(&p).unwrap()).unwrap();
            change_as(
                owner_b,
                &root,
                &Mutation::Trash {
                    relative: name,
                    expected: rev,
                },
                &[],
                &|| true,
                |f| {
                    fs::remove_file(f).unwrap();
                    Ok(())
                },
            )
            .unwrap();
        }

        // Window A's snapshot must not have been evicted by Window B's 55 trashes.
        change_as(
            owner_a,
            &root,
            &Mutation::RestoreTrash {
                relative: "a.txt".into(),
                receipt: token_a,
            },
            &[],
            &|| true,
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&file_a).unwrap(), "from-window-a");
    }
}

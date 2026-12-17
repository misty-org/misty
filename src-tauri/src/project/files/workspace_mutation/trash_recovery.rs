//! Orca file-explorer-delete-undo-snapshot and useFileDeletion (298e0587,
//! MIT, Lovecast Inc.). The webview gets a one-use receipt, never the bytes.
//! Undo re-creates the original path. System Trash stays under OS control.
use super::super::{is_image, MAX_READ_BYTES};
use super::{
    failure, rename_new, review, revision, workspace_spelling, CheckedDir, OsStr, Path, CHANGED,
};
use std::{
    collections::VecDeque,
    io::{Read, Write},
    sync::Mutex,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const EXPIRED: &str = "File history expired. Check the system Trash for the original.";
const KEEP: usize = 50;
const TTL: Duration = Duration::from_secs(30 * 60);
static HISTORY: Mutex<VecDeque<Snapshot>> = Mutex::new(VecDeque::new());

#[derive(Clone, Copy)]
pub(super) struct Owner<'a> {
    pub(super) window: &'a str,
    pub(super) account: &'a str,
}

#[derive(PartialEq, Eq)]
struct Scope {
    window: String,
    account: String,
    path: std::path::PathBuf,
    parent: review::Identity,
    relative: String,
}

impl Owner<'_> {
    fn scope(self, dir: &CheckedDir, name: &OsStr, relative: &str) -> Result<Scope, String> {
        let meta = ::files::fs::symlink_metadata(dir.path()).map_err(failure)?;
        let canonical = ::files::fs::canonicalize(dir.path()).map_err(failure)?;
        if !meta.is_dir() || workspace_spelling(&canonical) != workspace_spelling(dir.path()) {
            return Err(CHANGED.into());
        }
        Ok(Scope {
            window: self.window.to_owned(),
            account: self.account.to_owned(),
            path: dir.path().join(name),
            relative: relative.to_owned(),
            parent: review::identity(dir.path(), &meta)?,
        })
    }
}

pub(super) struct Snapshot {
    scope: Scope,
    token: String,
    when: Instant,
    restored: bool,
    text: Zeroizing<Vec<u8>>,
    #[cfg(unix)]
    mode: u32,
}

pub(super) fn capture(
    owner: Owner<'_>,
    parent: &CheckedDir,
    name: &OsStr,
    relative: &str,
    expected: &str,
) -> Option<Snapshot> {
    let scope = owner.scope(parent, name, relative).ok()?;
    if is_image(&scope.path) || review::sensitive(Path::new(relative)) {
        return None;
    }
    let file = parent.open_file(name).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file()
        || meta.len() > MAX_READ_BYTES as u64
        || revision(&scope.path, &meta)?.as_str() != expected
    {
        return None;
    }
    if review::file_identity(&file).ok()?
        != review::identity(&scope.path, &parent.metadata(name).ok()?).ok()?
    {
        return None;
    }
    let mut text = Zeroizing::new(Vec::with_capacity(meta.len() as usize));
    (&file).take(meta.len()).read_to_end(&mut text).ok()?;
    if text.len() as u64 != meta.len()
        || std::str::from_utf8(&text)
            .ok()?
            .contains(['\0', '\u{fffd}'])
        || revision(&scope.path, &file.metadata().ok()?)?.as_str() != expected
    {
        return None;
    }
    Some(Snapshot {
        scope,
        token: uuid::Uuid::new_v4().to_string(),
        when: Instant::now(),
        restored: false,
        text,
        #[cfg(unix)]
        mode: std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777,
    })
}

impl Snapshot {
    pub(super) fn remember(self, previous: Option<&str>) -> Option<String> {
        let mut history = HISTORY.lock().ok()?;
        history
            .retain(|entry| entry.when.elapsed() < TTL && previous != Some(entry.token.as_str()));
        while history
            .iter()
            .filter(|e| {
                e.scope.window == self.scope.window && e.scope.account == self.scope.account
            })
            .count()
            >= KEEP
        {
            if let Some(pos) = history.iter().position(|e| {
                e.scope.window == self.scope.window && e.scope.account == self.scope.account
            }) {
                history.remove(pos);
            } else {
                break;
            }
        }
        let token = self.token.clone();
        history.push_back(self);
        Some(token)
    }

    pub(super) fn check_redo(&self, token: &str) -> Result<(), String> {
        let history = HISTORY.lock().map_err(|_| EXPIRED)?;
        let saved = history
            .iter()
            .find(|s| {
                s.restored && s.token == token && s.scope == self.scope && s.when.elapsed() < TTL
            })
            .ok_or(EXPIRED)?;
        if saved.text != self.text {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

pub(super) fn restore(
    owner: Owner<'_>,
    parent: &CheckedDir,
    name: &OsStr,
    relative: &str,
    token: &str,
    authorized: &dyn Fn() -> bool,
) -> Result<Option<String>, String> {
    let scope = owner.scope(parent, name, relative)?;
    let mut history = HISTORY.lock().map_err(|_| EXPIRED)?;
    history.retain(|entry| entry.when.elapsed() < TTL);
    let saved = history
        .iter_mut()
        .find(|s| !s.restored && s.token == token && s.scope == scope)
        .ok_or(EXPIRED)?;
    // Publish atomically with a no-replace rename. A failed write must not
    // consume the name or leave a partial file at the original path.
    let temporary = format!(".misty-restore-{}", uuid::Uuid::new_v4());
    let stage = OsStr::new(&temporary);
    let path = parent.path().join(stage);
    let mut file = parent.create_file(stage).map_err(failure)?;
    let result = (|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))
                .map_err(failure)?;
        }
        file.write_all(&saved.text).map_err(failure)?;
        let staged = parent.open_file(stage).map_err(failure)?;
        let mut checked = Zeroizing::new(Vec::with_capacity(saved.text.len()));
        if review::file_identity(&file)? != review::file_identity(&staged)? {
            return Err(CHANGED.into());
        }
        staged
            .take(saved.text.len() as u64 + 1)
            .read_to_end(&mut checked)
            .map_err(failure)?;
        if checked != saved.text {
            return Err(CHANGED.into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(saved.mode))
                .map_err(failure)?;
        }
        file.sync_all().map_err(failure)?;
        if review::file_identity(&file)?
            != review::identity(&path, &parent.metadata(stage).map_err(failure)?)?
            || owner.scope(parent, name, relative)? != scope
            || !authorized()
        {
            return Err(CHANGED.into());
        }
        rename_new(parent, stage, parent, name).map_err(failure)?;
        saved.restored = true;
        Ok(file
            .metadata()
            .ok()
            .and_then(|meta| revision(&scope.path, &meta)))
    })();
    if result.is_err() {
        if let (Ok(a), Ok(b)) = (review::file_identity(&file), parent.metadata(stage)) {
            if review::identity(&path, &b).ok() == Some(a) {
                let _ = parent.remove_file(stage);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::{change, change_as, Mutation};
    use super::*;
    use std::fs;

    #[test]
    fn trash_undo_is_bound_to_the_owner_and_path_and_redo_never_deletes_edits() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let path = root.join("tool");
        fs::write(&path, "echo ☁\r\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o751)).unwrap();
        }
        let token = || revision(&path, &fs::metadata(&path).unwrap()).unwrap();
        let remove =
            |p: &Path| fs::rename(p, root.join(uuid::Uuid::new_v4().to_string())).map_err(failure);
        let never = |_: &Path| -> Result<(), String> { panic!("unexpected Trash") };
        let trash = Mutation::Trash {
            relative: "tool".into(),
            expected: token(),
        };
        let receipt = change(&root, &trash, &[], remove).unwrap().unwrap();
        let restore = |name: &str| Mutation::RestoreTrash {
            relative: name.into(),
            receipt: receipt.clone(),
        };
        let undo = restore("tool");
        assert!(change(&root, &restore("other"), &[], never).is_err());
        for owner in [
            Owner {
                window: "test",
                account: "other",
            },
            Owner {
                window: "other",
                account: "owner",
            },
        ] {
            assert!(change_as(owner, &root, &undo, &[], &|| true, never).is_err());
        }
        assert!(change_as(
            Owner {
                account: "owner",
                window: "test"
            },
            &root,
            &undo,
            &[],
            &|| false,
            never
        )
        .is_err());
        assert!(!path.exists());
        fs::write(&path, "someone else").unwrap();
        assert!(change(&root, &undo, &[], never).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "someone else");
        fs::remove_file(&path).unwrap();
        assert_eq!(change(&root, &undo, &[], never).unwrap(), Some(token()));
        assert_eq!(fs::read_to_string(&path).unwrap(), "echo ☁\r\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o751
            );
        }
        assert!(change(&root, &undo, &[], never).is_err());
        let redo = || Mutation::RedoTrash {
            relative: "tool".into(),
            receipt: receipt.clone(),
            expected: token(),
        };
        let before = redo();
        fs::write(&path, "new text").unwrap();
        assert!(change(&root, &before, &[], never).is_err());
        assert!(change(&root, &redo(), &[], never).is_err());
        fs::write(&path, "echo ☁\r\n").unwrap();
        let next = change(&root, &redo(), &[], remove).unwrap().unwrap();
        assert_ne!(next, receipt);
        assert!(change(&root, &undo, &[], never).is_err());
        let again = Mutation::RestoreTrash {
            relative: "tool".into(),
            receipt: next,
        };
        assert_eq!(change(&root, &again, &[], never).unwrap(), Some(token()));
    }

    #[test]
    fn unsafe_text_and_links_get_no_undo_receipt() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let no_snapshot = |name: &str| {
            let path = root.join(name);
            let expected = revision(&path, &fs::metadata(&path).unwrap()).unwrap();
            let request = Mutation::Trash {
                relative: name.into(),
                expected,
            };
            assert!(
                change(&root, &request, &[], |_| Ok(())).unwrap().is_none(),
                "{name}"
            );
        };
        for (name, data) in [
            ("raw", vec![0xff]),
            ("bad", "\u{fffd}".as_bytes().to_vec()),
            ("binary", vec![0]),
            ("huge", vec![32; MAX_READ_BYTES + 1]),
            (".env", b"SECRET=dummy".to_vec()),
        ] {
            fs::write(root.join(name), data).unwrap();
            no_snapshot(name);
        }
        fs::write(root.join("plain"), "example").unwrap();
        fs::hard_link(root.join("plain"), root.join("alias")).unwrap();
        no_snapshot("plain");
    }
}

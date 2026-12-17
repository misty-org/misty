//! Orca useFileDuplicate, import-copy-name and bounded-filename-suffix,
//! 298e0587 (MIT, Copyright (c) 2026 Lovecast Inc.). Keep the search and
//! exclusive publish together on the host so a stale renderer can't pick
//! an unrelated destination.
use super::{
    failure, part, rename_new,
    review::{self, Snapshot},
    revision, Access, CheckedDir, OsStr, Path, PathBuf, CHANGED, INVALID,
};
use std::io::{self, Read};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn candidate(name: &str, n: usize, directory: bool) -> String {
    let dot = name
        .rfind('.')
        .filter(|i| !directory && *i > 0)
        .unwrap_or(name.len());
    let (stem, ext) = name.split_at(dot);
    let suffix = if n == 1 {
        " copy".into()
    } else {
        format!(" copy {n}")
    };
    // A pre-existing name above the byte limit is on a filesystem which
    // counts code units. Cut at complete scalar boundaries in either case.
    let size = |ch: char| {
        if name.len() > 255 {
            ch.len_utf16()
        } else {
            ch.len_utf8()
        }
    };
    let clamp = |text: &str, mut remaining: usize| {
        text.chars()
            .take_while(|c| {
                if let Some(rest) = remaining.checked_sub(size(*c)) {
                    remaining = rest;
                    true
                } else {
                    false
                }
            })
            .collect::<String>()
    };
    let budget = 255 - suffix.len();
    let short = clamp(stem, budget.saturating_sub(ext.chars().map(size).sum()));
    if short.is_empty() {
        format!("{}{suffix}", clamp(name, budget))
    } else {
        format!("{short}{suffix}{ext}")
    }
}

#[cfg(unix)]
fn stage_dir(parent: &CheckedDir, stage: &Snapshot) -> Result<::files::fs::File, String> {
    let handle = ::files::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(parent.path().join(&stage.name))
        .map_err(failure)?;
    stage.check(parent, &handle.metadata().map_err(failure)?)?;
    Ok(handle)
}

// Clean up only entries that we created. Unexpected or replaced entries
// belong to someone else, even in a random temporary folder.
fn discard(parent: &CheckedDir, stage: &Snapshot) {
    let current = || parent.metadata(&stage.name).ok();
    let Some(meta) = current() else { return };
    if let Some(children) = &stage.children {
        let ours =
            |meta| review::identity(&parent.path().join(&stage.name), meta).ok() == Some(stage.key);
        if !ours(&meta) {
            return;
        }
        // A read-only source can yield a completed read-only stage. Remove
        // only our own write restriction, by verified handle, on rollback.
        #[cfg(unix)]
        if meta.permissions().mode() & 0o200 == 0 && !children.is_empty() {
            let Ok(handle) = stage_dir(parent, stage) else {
                return;
            };
            if handle
                .set_permissions(std::fs::Permissions::from_mode(0o700))
                .is_err()
            {
                return;
            }
        }
        if let Ok(dir) = parent.child(&stage.name, Access::Write) {
            for child in children {
                discard(&dir, child);
            }
        }
        if current().as_ref().is_some_and(ours) {
            let _ = parent.remove_dir(&stage.name);
        }
    } else if stage.check(parent, &meta).is_ok() {
        let _ = parent.remove_file(&stage.name);
    }
}

fn stage_copy(
    from: &CheckedDir,
    source: &Snapshot,
    to: &CheckedDir,
    name: &OsStr,
) -> Result<Snapshot, String> {
    let meta = from.metadata(&source.name).map_err(failure)?;
    source.check(from, &meta)?;
    let path = to.path().join(name);
    if let Some(children) = &source.children {
        let dir = from.child(&source.name, Access::Read).map_err(failure)?;
        to.create_dir(name).map_err(failure)?;
        let created = to.metadata(name).map_err(failure)?;
        if !created.is_dir() {
            return Err(CHANGED.into());
        }
        let mut staged = Snapshot::entry(to, name, &created)?;
        let result = (|| {
            let dest = to.child(name, Access::Write).map_err(failure)?;
            if !dest.read_dir().map_err(failure)?.is_empty() {
                return Err(CHANGED.into());
            }
            #[cfg(unix)]
            let handle = {
                let handle = stage_dir(to, &staged)?;
                handle
                    .set_permissions(std::fs::Permissions::from_mode(0o700))
                    .map_err(failure)?;
                handle
            };
            let copied = staged.children.as_mut().ok_or(CHANGED)?;
            for child in children {
                copied.push(stage_copy(&dir, child, &dest, &child.name)?);
            }
            #[cfg(unix)]
            handle
                .set_permissions(std::fs::Permissions::from_mode(
                    meta.permissions().mode() & 0o777,
                ))
                .map_err(failure)?;
            let current = to.metadata(name).map_err(failure)?;
            if review::identity(&path, &current)? != staged.key {
                return Err(CHANGED.into());
            }
            staged.token = revision(&path, &current).ok_or(CHANGED)?;
            Ok(())
        })();
        if let Err(error) = result {
            discard(to, &staged);
            return Err(error);
        }
        return Ok(staged);
    }
    let input = from.open_file(&source.name).map_err(failure)?;
    if review::file_identity(&input)? != source.key {
        return Err(CHANGED.into());
    }
    source.check(from, &input.metadata().map_err(failure)?)?;
    let mut output = to.create_file(name).map_err(failure)?;
    let result = (|| {
        #[cfg(unix)]
        output
            .set_permissions(std::fs::Permissions::from_mode(0o600))
            .map_err(failure)?;
        let copied = io::copy(&mut (&input).take(meta.len()), &mut output).map_err(failure)?;
        if copied != meta.len() || review::file_identity(&input)? != source.key {
            return Err(CHANGED.into());
        }
        source.check(from, &input.metadata().map_err(failure)?)?;
        #[cfg(unix)]
        output
            .set_permissions(std::fs::Permissions::from_mode(
                meta.permissions().mode() & 0o777,
            ))
            .map_err(failure)?;
        output.sync_data().map_err(failure)
    })();
    let key = review::file_identity(&output)?;
    #[cfg(not(windows))]
    let written = output.metadata().map_err(failure)?;
    drop(output);
    // Windows finalizes last-write time when the writing handle closes.
    #[cfg(windows)]
    let written = to.metadata(name).map_err(failure)?;
    let stage = Snapshot::entry(to, name, &written)?;
    if stage.key != key || (result.is_ok() && written.len() != meta.len()) {
        return Err(CHANGED.into());
    }
    if let Err(error) = result {
        discard(to, &stage);
        return Err(error);
    }
    Ok(stage)
}

pub(super) fn duplicate(
    root: &Path,
    parent: &CheckedDir,
    name: &OsStr,
    expected: &str,
    relative: &str,
    links: &[PathBuf],
    authorized: &dyn Fn() -> bool,
) -> Result<(), String> {
    let source = review::snapshot(root, parent, name, expected, relative, links)?;
    let original = name.to_str().ok_or(INVALID)?;
    let stage_name = format!(".misty-copying-{}", uuid::Uuid::new_v4());
    let stage = OsStr::new(&stage_name);
    let staged = stage_copy(parent, &source, parent, stage)?;
    let result = (|| {
        let mut races = 0;
        for n in 1..10_000 {
            let next = candidate(original, n, source.children.is_some());
            let to = part(&next)?;
            match parent.metadata(to) {
                Ok(_) => continue,
                Err(err) if err.kind() == io::ErrorKind::NotFound => (),
                Err(err) => return Err(failure(err)),
            }
            review::target(&parent.path().join(to), links)?;
            let folder = relative.rsplit_once('/').map_or("", |(dir, _)| dir);
            review::directory(root, folder, links)?;
            staged.validate(parent)?;
            source.validate(parent)?;
            if !authorized() {
                return Err(CHANGED.into());
            }
            source.check(parent, &parent.metadata(name).map_err(failure)?)?;
            staged.check(parent, &parent.metadata(stage).map_err(failure)?)?;
            match rename_new(parent, stage, parent, to) {
                Ok(()) => return Ok(()),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists && races < 10 => races += 1,
                Err(err) => return Err(failure(err)),
            }
        }
        Err("There are too many copies already.".into())
    })();
    if result.is_err() {
        discard(parent, &staged);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::{change, Mutation};
    use super::*;
    use std::fs;

    #[test]
    fn copy_names_match_the_upstream_unicode_and_extension_fixtures() {
        let candidate = |name: &str, n| super::candidate(name, n, false);
        assert_eq!(candidate(".profile", 1), ".profile copy");
        assert_eq!(candidate("ui.test.tsx", 2), "ui.test copy 2.tsx");
        assert_eq!(
            candidate(&format!("{}x.txt", "한".repeat(83)), 1),
            format!("{} copy.txt", "한".repeat(82))
        );
        assert_eq!(
            candidate(&format!("a.{}", "x".repeat(252)), 2),
            format!("a.{} copy 2", "x".repeat(246))
        );
        assert_eq!(
            candidate(&format!("{}.txt", "한".repeat(170)), 1),
            format!("{} copy.txt", "한".repeat(170))
        );
        assert_eq!(
            candidate(&format!("{}.txt", "🦀".repeat(125)), 1),
            format!("{} copy.txt", "🦀".repeat(123))
        );
    }

    #[test]
    fn copies_only_the_reviewed_regular_file_and_never_overwrites_a_sibling() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let dir = root.join("src");
        fs::create_dir(&dir).unwrap();
        let file = dir.join("a.bin");
        fs::write(&file, [0, 255, 1]).unwrap();
        fs::write(dir.join("a copy.bin"), "keep").unwrap();
        let request = |relative: &str| {
            let path = root.join(relative);
            Mutation::Duplicate {
                relative: relative.into(),
                expected: revision(&path, &fs::metadata(&path).unwrap()).unwrap(),
            }
        };
        let apply = |req: &Mutation| change(&root, req, &[], |_| panic!("unexpected trash"));
        let first = request("src/a.bin");
        apply(&first).unwrap();
        assert_eq!(fs::read(dir.join("a copy 2.bin")).unwrap(), [0, 255, 1]);
        assert_eq!(fs::read_to_string(dir.join("a copy.bin")).unwrap(), "keep");
        fs::write(&file, "replacement").unwrap();
        assert_eq!(apply(&first).unwrap_err(), CHANGED);
        fs::write(dir.join(".env"), "private").unwrap();
        assert!(apply(&request("src")).is_err());
        assert!(apply(&request("src/.env")).is_err());
        #[cfg(unix)]
        {
            fs::hard_link(&file, dir.join("hard")).unwrap();
            assert!(apply(&request("src/hard")).is_err());
            std::os::unix::fs::symlink(&file, dir.join("soft")).unwrap();
            assert!(apply(&request("src/soft")).is_err());
        }
        assert!(fs::read_dir(&dir).unwrap().all(|item| !item
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".misty-")));
    }

    #[test]
    fn copy_folders_preserves_the_tree_and_deconflicts_a_dotted_folder_as_a_whole() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let source = root.join("ui.test");
        fs::create_dir_all(source.join("nested/empty")).unwrap();
        fs::write(source.join("nested/.hidden"), [0, 255, 1]).unwrap();
        fs::write(root.join("ui.test copy"), "keep").unwrap();
        let request = Mutation::Duplicate {
            relative: "ui.test".into(),
            expected: revision(&source, &fs::metadata(&source).unwrap()).unwrap(),
        };
        change(&root, &request, &[root.clone()], |_| panic!()).unwrap();
        let dest = root.join("ui.test copy 2");
        assert!(dest.join("nested/empty").is_dir());
        assert_eq!(fs::read(dest.join("nested/.hidden")).unwrap(), [0, 255, 1]);
        assert_eq!(
            fs::read_to_string(root.join("ui.test copy")).unwrap(),
            "keep"
        );
        fs::write(source.join("nested/.hidden"), "independent").unwrap();
        assert_eq!(fs::read(dest.join("nested/.hidden")).unwrap(), [0, 255, 1]);
        fs::write(source.join("new"), "added").unwrap();
        assert_eq!(
            change(&root, &request, &[], |_| panic!()).unwrap_err(),
            CHANGED
        );
        assert!(!root.join("ui.test copy 3").exists());
    }

    #[test]
    fn copy_rejects_nested_protected_entries_and_never_leaves_a_partial_tree() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let source = root.join("src");
        let deep = source.join("nested");
        fs::create_dir_all(&deep).unwrap();
        fs::write(source.join("ordinary"), "copy").unwrap();
        let reject = |links: &[PathBuf]| {
            let request = Mutation::Duplicate {
                relative: "src".into(),
                expected: revision(&source, &fs::metadata(&source).unwrap()).unwrap(),
            };
            assert!(change(&root, &request, links, |_| panic!()).is_err());
            assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        };
        reject(&[deep.clone()]);
        reject(&[root.join("src copy/linked")]);
        for private in [".env.prod", ".GIT", "id_ed25519", ".npmrc", "config.pem"] {
            fs::write(deep.join(private), "private").unwrap();
            reject(&[]);
            fs::remove_file(deep.join(private)).unwrap();
        }
        #[cfg(unix)]
        {
            fs::hard_link(source.join("ordinary"), deep.join("other")).unwrap();
            reject(&[]);
            fs::remove_file(deep.join("other")).unwrap();
            std::os::unix::fs::symlink(&source, deep.join("loop")).unwrap();
            reject(&[]);
        }
    }

    #[test]
    fn late_source_changes_abort_and_cleanup_ignores_foreign_staged_content() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let source = root.join("src");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("a"), "a").unwrap();
        fs::write(source.join("b"), "b").unwrap();
        let parent = CheckedDir::open(&root, Access::Write).unwrap();
        let expected = revision(&source, &fs::metadata(&source).unwrap()).unwrap();
        let snap =
            review::snapshot(&root, &parent, OsStr::new("src"), &expected, "src", &[]).unwrap();
        let staged = stage_copy(&parent, &snap, &parent, OsStr::new("stage")).unwrap();
        fs::write(source.join("a"), "changed deep inside").unwrap();
        assert!(snap.validate(&parent).is_err());
        fs::write(root.join("stage/a"), "changed by another process").unwrap();
        fs::write(root.join("stage/extra"), "unrelated").unwrap();
        assert!(staged.validate(&parent).is_err());
        discard(&parent, &staged);
        assert_eq!(
            fs::read_to_string(root.join("stage/a")).unwrap(),
            "changed by another process"
        );
        assert_eq!(
            fs::read_to_string(root.join("stage/extra")).unwrap(),
            "unrelated"
        );
        assert!(!root.join("stage/b").exists());
    }

    #[test]
    fn directory_replacement_cannot_publish_or_remove_an_unrelated_tree() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let source = root.join("src");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("a"), "a").unwrap();
        let parent = CheckedDir::open(&root, Access::Write).unwrap();
        let expected = revision(&source, &fs::metadata(&source).unwrap()).unwrap();
        let snap =
            review::snapshot(&root, &parent, OsStr::new("src"), &expected, "src", &[]).unwrap();
        let staged = stage_copy(&parent, &snap, &parent, OsStr::new("stage")).unwrap();
        let opened = parent
            .child(OsStr::new("stage"), Access::Read)
            .unwrap()
            .open_file(OsStr::new("a"))
            .unwrap();
        let held = review::file_identity(&opened).unwrap();
        fs::rename(root.join("stage"), root.join("moved")).unwrap();
        fs::create_dir(root.join("stage")).unwrap();
        fs::write(root.join("stage/a"), "a").unwrap();
        assert_eq!(review::file_identity(&opened).unwrap(), held);
        assert_ne!(
            review::file_identity(
                &parent
                    .child(OsStr::new("stage"), Access::Read)
                    .unwrap()
                    .open_file(OsStr::new("a"))
                    .unwrap()
            )
            .unwrap(),
            held
        );
        assert!(staged.validate(&parent).is_err());
        discard(&parent, &staged);
        assert_eq!(fs::read_to_string(root.join("stage/a")).unwrap(), "a");
        assert_eq!(fs::read_to_string(root.join("moved/a")).unwrap(), "a");
    }

    #[test]
    fn revoked_before_publish_discards_a_complete_private_stage_without_touching_source() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let source = root.join("src");
        fs::create_dir_all(source.join("nested")).unwrap();
        fs::write(source.join("nested/file"), "keep").unwrap();
        #[cfg(unix)]
        fs::set_permissions(source.join("nested"), fs::Permissions::from_mode(0o500)).unwrap();
        let parent = CheckedDir::open(&root, Access::Write).unwrap();
        let expected = revision(&source, &fs::metadata(&source).unwrap()).unwrap();
        let deny = || {
            let stage = fs::read_dir(&root)
                .unwrap()
                .flatten()
                .find(|item| {
                    item.file_name()
                        .to_string_lossy()
                        .starts_with(".misty-copying-")
                })
                .unwrap();
            assert_eq!(
                fs::read_to_string(stage.path().join("nested/file")).unwrap(),
                "keep"
            );
            assert!(!root.join("src copy").exists());
            false
        };
        let name = OsStr::new("src");
        let result = duplicate(&root, &parent, name, &expected, "src", &[], &deny);
        assert_eq!(result.unwrap_err(), CHANGED);
        #[cfg(unix)]
        {
            let nested = source.join("nested");
            assert_eq!(
                fs::metadata(&nested).unwrap().permissions().mode() & 0o777,
                0o500
            );
            fs::set_permissions(nested, fs::Permissions::from_mode(0o700)).unwrap();
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(
            fs::read_to_string(source.join("nested/file")).unwrap(),
            "keep"
        );
    }
}

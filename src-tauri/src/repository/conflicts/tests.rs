// Isolated index fixtures. Never depend on the developer's worktree, hooks or identity.
use super::*;
use std::{fs, path::PathBuf};

const NAME: &str = "draft [test].txt";

fn fixture(stages: &[u8], text: Option<&[u8]>) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let git = require_git().unwrap();
    git.in_dir(&root)
        .args(["init", "--quiet", "-b", "fixture"])
        .run()
        .unwrap();
    git.in_dir(&root)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "base",
        ])
        .run()
        .unwrap();
    let repo = git2::Repository::open(&root).unwrap();
    let info = stages
        .iter()
        .map(|stage| {
            let id = repo.blob(format!("side {stage}\n").as_bytes()).unwrap();
            format!("100644 {id} {stage}\t{NAME}\n")
        })
        .collect::<String>();
    git.in_dir(&root)
        .args(["update-index", "--index-info"])
        .input(info.into_bytes())
        .run()
        .unwrap();
    if let Some(bytes) = text {
        fs::write(root.join(NAME), bytes).unwrap();
    }
    (dir, root)
}

#[test]
fn saves_only_reviewed_text_and_marks_resolved_separately() {
    let (_dir, root) = fixture(
        &[1, 2, 3],
        Some(b"<<<<<<< ours\na\n=======\nb\n>>>>>>> theirs\n"),
    );
    let initial = inspect(&root, NAME).unwrap();
    assert_eq!(initial.kind, "both_modified");
    assert!(resolve(
        &root,
        NAME,
        &initial.revision,
        Resolution::MarkResolved,
        || Ok(())
    )
    .is_err());
    let content = "a\nb\n".to_owned();
    let saved = resolve(
        &root,
        NAME,
        &initial.revision,
        Resolution::Save {
            content: content.clone(),
        },
        || Ok(()),
    )
    .unwrap()
    .unwrap();
    assert_eq!(saved.text.as_ref(), Some(&content));
    assert_ne!(saved.revision, initial.revision);
    assert!(resolve(
        &root,
        NAME,
        &initial.revision,
        Resolution::MarkResolved,
        || Ok(())
    )
    .is_err());
    resolve(
        &root,
        NAME,
        &saved.revision,
        Resolution::MarkResolved,
        || Ok(()),
    )
    .unwrap();
    assert!(inspect(&root, NAME).is_err());
    let repo = git2::Repository::open(&root).unwrap();
    assert_eq!(
        repo.index()
            .unwrap()
            .get_path(Path::new(NAME), 0)
            .unwrap()
            .id,
        git2::Oid::hash_object(git2::ObjectType::Blob, content.as_bytes()).unwrap()
    );
}

#[test]
fn rechecks_unmerged_state_content_owner_and_exact_path_under_lock() {
    let (_dir, root) = fixture(&[2, 3], Some(b"same\n"));
    let original = inspect(&root, NAME).unwrap();
    assert_eq!(original.kind, "both_added");
    assert!(resolve(
        &root,
        NAME,
        &original.revision,
        Resolution::KeepDeletion,
        || Ok(())
    )
    .is_err());
    assert!(resolve(
        &root,
        NAME,
        &original.revision,
        Resolution::MarkResolved,
        || Err(DIRTY.into())
    )
    .is_err());
    fs::write(root.join(NAME), "new!\n").unwrap();
    assert!(resolve(
        &root,
        NAME,
        &original.revision,
        Resolution::Save {
            content: "bad".into()
        },
        || Ok(())
    )
    .is_err());
    assert_eq!(fs::read_to_string(root.join(NAME)).unwrap(), "new!\n");
    fs::write(root.join(NAME), "same\n").unwrap();
    require_git()
        .unwrap()
        .in_dir(&root)
        .args(["--literal-pathspecs", "add", "--", NAME])
        .run()
        .unwrap();
    assert!(resolve(
        &root,
        NAME,
        &original.revision,
        Resolution::MarkResolved,
        || Ok(())
    )
    .is_err());
    for unsafe_path in [
        "",
        ".",
        "..",
        "../file",
        ".git/index",
        "-u",
        ":(glob)*",
        "/etc/hosts",
    ] {
        assert!(inspect(&root, unsafe_path).is_err());
    }
}

#[test]
fn offers_only_live_delete_modify_choices() {
    for (text, deletion) in [(Some("saved"), true), (None, true), (Some("saved"), false)] {
        let (_dir, root) = fixture(&[1, 3], text.map(str::as_bytes));
        let live = inspect(&root, NAME).unwrap();
        assert_eq!(live.kind, "deleted_by_us");
        assert!(resolve(
            &root,
            NAME,
            &live.revision,
            Resolution::MarkResolved,
            || Ok(())
        )
        .is_err());
        if text.is_none() {
            assert!(resolve(&root, NAME, &live.revision, Resolution::KeepFile, || Ok(())).is_err());
        }
        let action = if deletion {
            Resolution::KeepDeletion
        } else {
            Resolution::KeepFile
        };
        resolve(&root, NAME, &live.revision, action, || Ok(())).unwrap();
        assert_eq!(root.join(NAME).exists(), !deletion);
        assert!(!git2::Repository::open(&root)
            .unwrap()
            .index()
            .unwrap()
            .has_conflicts());
    }
}

#[test]
fn binary_oversize_and_symlink_are_not_resolution_targets() {
    let (_dir, root) = fixture(&[1, 2, 3], Some(b"\0binary"));
    assert!(inspect(&root, NAME).is_err());
    fs::write(root.join(NAME), vec![b'a'; MAX_READ_BYTES + 1]).unwrap();
    assert!(inspect(&root, NAME).is_err());
    #[cfg(unix)]
    {
        fs::remove_file(root.join(NAME)).unwrap();
        fs::write(root.join("other"), "unrelated").unwrap();
        std::os::unix::fs::symlink(root.join("other"), root.join(NAME)).unwrap();
        assert!(inspect(&root, NAME).is_err());
    }
}

//! Misty's reviewed multi-selection adaptation of Orca useFileExplorerMoveDrop
//! and file-explorer-batch-deletion (298e0587, MIT, Lovecast Inc.).
use super::{
    failure, move_entry, part, review, revision, MoveSource, MutationResult, Path, PathBuf,
    CHANGED, INVALID,
};
use std::{collections::HashSet, io::ErrorKind};

pub(super) fn apply(
    root: &Path,
    items: &[MoveSource],
    destination: &str,
    expected: Option<&str>,
    links: &[PathBuf],
    authorized: impl Fn() -> bool,
) -> Result<MutationResult, String> {
    if !(1..=50).contains(&items.len()) {
        return Err(INVALID.into());
    }
    let held = move_entry::Destination::verify(root, destination, expected, links)?;
    let target = review::directory(root, destination, links)?;
    let mut names = HashSet::new();
    let mut reviewed = Vec::new();
    // Do the cheap preconditions for the entire selection before moving anything.
    for item in items {
        let relative = item.relative.as_str();
        let (folder, leaf) = relative.rsplit_once('/').unwrap_or(("", relative));
        let name = part(leaf)?;
        if review::sensitive(Path::new(relative)) {
            return Err("This item may contain secrets. It cannot be copied or moved here.".into());
        }
        let parent = review::directory(root, folder, links)?;
        let path = parent.path().join(name);
        if relative.starts_with('/')
            || parent.path() == target.path()
            || review::within(target.path(), &path)
            || !names.insert(leaf.to_lowercase())
            || items.iter().any(|other| {
                other.relative != relative
                    && review::within(Path::new(relative), Path::new(&other.relative))
            })
        {
            return Err(INVALID.into());
        }
        let meta = parent.metadata(name).map_err(failure)?;
        review::identity(&path, &meta)?;
        if revision(&path, &meta).as_ref() != Some(&item.expected) {
            return Err(CHANGED.into());
        }
        review::target(&path, links)?;
        review::target(&target.path().join(name), links)?;
        match target.metadata(name) {
            Err(error) if error.kind() == ErrorKind::NotFound => (),
            Ok(_) => return Err("An item with that name already exists.".into()),
            Err(error) => return Err(failure(error)),
        }
        reviewed.push((item, parent, name));
    }
    let mut revisions = Vec::new();
    for (item, parent, name) in reviewed {
        let apply_one = || {
            if !authorized() {
                return Err(CHANGED.into());
            }
            let fresh = held.refresh()?;
            if revisions.is_empty() && fresh.as_deref() != expected {
                return Err(CHANGED.into());
            }
            move_entry::move_entry(
                root,
                &parent,
                name,
                &item.expected,
                &item.relative,
                destination,
                fresh.as_deref(),
                links,
                &authorized,
            )
        };
        match apply_one() {
            Ok(token) => revisions.push(token),
            Err(error) if revisions.is_empty() => return Err(error),
            Err(error) => {
                return Ok(MutationResult::Moved {
                    revisions,
                    error: Some(error),
                })
            }
        }
    }
    Ok(MutationResult::Moved {
        revisions,
        error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn reviewed_batch_checks_all_before_start_and_reports_a_partial_move() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let token = |item: &str| {
            revision(&root.join(item), &fs::metadata(root.join(item)).unwrap()).unwrap()
        };
        let items: Vec<_> = ["a", "b", "c"]
            .iter()
            .map(|name| {
                fs::write(root.join(name), name).unwrap();
                MoveSource {
                    relative: name.to_string(),
                    expected: token(name),
                }
            })
            .collect();
        fs::create_dir(root.join("dest")).unwrap();
        fs::write(root.join("dest/c"), "occupied").unwrap();
        assert!(apply(&root, &items, "dest", Some(&token("dest")), &[], || true).is_err());
        assert!(root.join("a").exists());
        fs::remove_file(root.join("dest/c")).unwrap();
        let sensitive = MoveSource {
            relative: ".env".into(),
            expected: "unused".into(),
        };
        let first = MoveSource {
            relative: "a".into(),
            expected: token("a"),
        };
        assert!(apply(
            &root,
            &[first, sensitive],
            "dest",
            Some(&token("dest")),
            &[],
            || true
        )
        .is_err());
        assert!(root.join("a").exists());
        let res = apply(&root, &items, "dest", Some(&token("dest")), &[], || {
            !root.join("dest/b").exists()
        })
        .unwrap();
        let MutationResult::Moved { revisions, error } = res else {
            panic!()
        };
        assert_eq!(
            revisions,
            vec![Some(token("dest/a")), Some(token("dest/b"))]
        );
        assert_eq!(error.as_deref(), Some(CHANGED));
        assert!(root.join("c").exists());
    }
}

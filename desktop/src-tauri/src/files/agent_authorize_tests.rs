use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use super::*;
use crate::agents::file_grants::{Caps, Grant};

struct Lent {
    _dir: tempfile::TempDir,
    folder: PathBuf,
    outside: PathBuf,
}

fn lent() -> Lent {
    let dir = tempfile::Builder::new()
        .prefix("misty-authorize-")
        .tempdir()
        .unwrap();
    let root = crate::agents::canonical(dir.path()).unwrap();
    let (folder, outside) = (root.join("lent"), root.join("outside"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "not lent").unwrap();
    Lent {
        _dir: dir,
        folder,
        outside,
    }
}

fn grant(root: &Path) -> Grant {
    Grant {
        id: "grant-1".into(),
        agent_id: "scout".into(),
        root: root.to_path_buf(),
        caps: Caps::ReadWrite,
        label: String::new(),
        created_at: 0,
        revoked_at: None,
    }
}

#[test]
fn a_new_file_in_a_lent_folder_is_inside_the_grant() {
    let lent = lent();
    let new = lent.folder.join("drafts").join("week").join("notes.md");

    let resolved = resolve(&new).unwrap();

    assert!(
        grant(&lent.folder).holds(&resolved),
        "{}",
        resolved.display()
    );
}

#[test]
fn a_link_in_a_lent_folder_that_points_outside_leads_outside_the_grant() {
    let lent = lent();
    symlink(&lent.outside, lent.folder.join("escape")).unwrap();
    let grant = grant(&lent.folder);

    for asked in [
        lent.folder.join("escape"),
        lent.folder.join("escape").join("secret.txt"),
        lent.folder.join("escape").join("new").join("planted.sh"),
    ] {
        let resolved = resolve(&asked).unwrap();
        assert!(inside(&resolved, &lent.outside), "{}", resolved.display());
        assert!(!grant.holds(&resolved), "{}", asked.display());
    }
}

#[test]
fn a_link_that_points_nowhere_is_refused() {
    let lent = lent();
    symlink(lent.outside.join("not-yet"), lent.folder.join("dangling")).unwrap();

    assert!(resolve(&lent.folder.join("dangling")).is_err());
    assert!(resolve(&lent.folder.join("dangling").join("new.txt")).is_err());
}

#[test]
fn parent_steps_are_refused_even_when_they_stay_inside() {
    let lent = lent();
    std::fs::create_dir_all(lent.folder.join("sub")).unwrap();

    assert!(resolve(&lent.folder.join("sub").join("..").join("notes.md")).is_err());
    assert!(resolve(&lent.folder.join("..").join("outside").join("secret.txt")).is_err());
}

#[test]
fn instructions_reached_through_a_harmless_name_are_still_found() {
    let lent = lent();
    std::fs::write(lent.folder.join("AGENTS.md"), "how to work").unwrap();
    std::fs::create_dir_all(lent.folder.join(".github").join("workflows")).unwrap();
    symlink(lent.folder.join("AGENTS.md"), lent.folder.join("notes.md")).unwrap();
    symlink(
        lent.folder.join(".github").join("workflows"),
        lent.folder.join("ci"),
    )
    .unwrap();

    for asked in [
        lent.folder.join("notes.md"),
        lent.folder.join("ci").join("deploy.yml"),
    ] {
        assert!(protected(&asked).is_none(), "{}", asked.display());
        let resolved = resolve(&asked).unwrap();
        assert!(protected(&resolved).is_some(), "{}", resolved.display());
    }
}

#[test]
fn undoing_an_agent_s_change_never_covers_newer_words() {
    let lent = lent();
    let file = lent.folder.join("notes.md");
    std::fs::write(&file, "the person's").unwrap();
    let (trashed, failures) = crate::files::trash::trash_paths(std::slice::from_ref(&file));
    assert!(failures.is_empty());
    let replaced = trashed[0].id.clone();
    std::fs::write(&file, "the agent's").unwrap();
    let hash = crate::files::agent_paths::tools::content_hash(&file)
        .unwrap()
        .flatten();

    std::fs::write(&file, "edited since").unwrap();
    assert!(put_back_replaced(&file, &replaced, hash.as_deref()).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "edited since");

    std::fs::write(&file, "the agent's").unwrap();
    assert!(put_back_replaced(&file, "not-an-id", hash.as_deref()).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "the agent's");

    put_back_replaced(&file, &replaced, hash.as_deref()).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "the person's");
}

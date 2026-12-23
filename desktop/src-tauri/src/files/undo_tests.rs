use super::*;
use crate::files::{arrange, ops, trash};

struct Scratch {
    _dir: tempfile::TempDir,
    root: PathBuf,
    window: String,
}

fn scratch() -> Scratch {
    let dir = tempfile::Builder::new()
        .prefix("misty-undo-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let window = format!("undo-{}", uuid::Uuid::new_v4());
    Scratch {
        _dir: dir,
        root,
        window,
    }
}

impl Scratch {
    fn file(&self, name: &str, body: &str) -> PathBuf {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        path
    }

    fn undo(&self) -> Result<UndoState, String> {
        step(&self.window, true)
    }

    fn redo(&self) -> Result<UndoState, String> {
        step(&self.window, false)
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_copy_edited_since_is_left_alone() {
    let here = scratch();
    let file = here.file("a.txt", "first");
    let made = ops::duplicate(&here.window, &[file]).unwrap();
    let copy = PathBuf::from(&made[0]);
    std::fs::write(&copy, "my own words").unwrap();
    assert!(here.undo().is_err());
    assert_eq!(read(&copy), "my own words");
    assert_eq!(state_of(&here.window), UndoState::default());
}

#[test]
fn a_new_folder_with_something_in_it_since_is_left_alone() {
    let here = scratch();
    ops::create(&here.window, &here.root, "New", true).unwrap();
    let inside = here.file("New/deep/a.txt", "mine");
    assert!(here.undo().is_err());
    assert_eq!(read(&inside), "mine");
}

#[test]
fn undoing_a_copy_trashes_it_and_redo_brings_it_back() {
    let here = scratch();
    let file = here.file("a.txt", "first");
    let copy = PathBuf::from(&ops::duplicate(&here.window, &[file]).unwrap()[0]);
    here.undo().unwrap();
    assert!(!copy.exists());
    assert!(trash::trashed_now()
        .iter()
        .any(|item| item.original_path == copy.display().to_string()));
    here.redo().unwrap();
    assert_eq!(read(&copy), "first");
}

#[test]
fn another_item_under_the_moved_name_is_never_taken_for_it() {
    let here = scratch();
    let from = here.file("a.txt", "moved");
    ops::rename(&here.window, &from, "b.txt").unwrap();
    let to = here.root.join("b.txt");
    std::fs::rename(&to, here.root.join("elsewhere.txt")).unwrap();
    std::fs::write(&to, "someone else's").unwrap();
    assert!(here.undo().is_err());
    assert_eq!(read(&to), "someone else's");
    assert!(!from.exists());
}

#[test]
fn a_move_never_goes_back_over_something_new() {
    let here = scratch();
    let from = here.file("a.txt", "moved");
    let to = here.root.join("b.txt");
    ops::rename(&here.window, &from, "b.txt").unwrap();
    std::fs::write(&from, "newer").unwrap();
    assert!(here.undo().is_err());
    assert_eq!((read(&from), read(&to)), ("newer".into(), "moved".into()));
    std::fs::remove_file(&from).unwrap();
    here.undo().unwrap();
    assert_eq!(read(&from), "moved");
}

#[test]
fn undoing_a_trash_puts_the_item_back_beside_a_newer_one() {
    let here = scratch();
    let file = here.file("a.txt", "old");
    trash::trash_now(&here.window, std::slice::from_ref(&file)).unwrap();
    std::fs::write(&file, "new").unwrap();
    here.undo().unwrap();
    assert_eq!(read(&file), "new");
    assert_eq!(read(&here.root.join("a 2.txt")), "old");
}

#[test]
fn a_folder_comes_back_whole_though_something_in_it_was_trashed_too() {
    let here = scratch();
    let inside = here.file("plans/a.txt", "a");
    let other = here.file("plans/b.txt", "b");
    let folder = here.root.join("plans");
    // As they may be listed in a search, either way around.
    for paths in [
        [inside.clone(), folder.clone()],
        [folder.clone(), inside.clone()],
    ] {
        trash::trash_now(&here.window, &paths).unwrap();
        assert!(!folder.exists());
        here.undo().unwrap();
        assert_eq!((read(&inside), read(&other)), ("a".into(), "b".into()));
        assert_eq!(std::fs::read_dir(&here.root).unwrap().count(), 1);
        here.redo().unwrap();
        assert!(!folder.exists());
        here.undo().unwrap();
        assert!(inside.exists() && other.exists());
    }
}

#[test]
fn one_that_stays_blocked_lets_the_earlier_ones_be_undone() {
    let here = scratch();
    let first = here.file("first.txt", "a");
    ops::rename(&here.window, &first, "earlier.txt").unwrap();
    let second = here.file("second.txt", "b");
    ops::rename(&here.window, &second, "later.txt").unwrap();
    here.file("second.txt", "someone else's");
    // The first time it stays on top, since what is in the way may go.
    assert!(here.undo().is_err() && !first.exists());
    assert!(here.undo().is_err() && !first.exists());
    here.undo().unwrap();
    assert!(first.exists());
    std::fs::remove_file(&second).unwrap();
    here.undo().unwrap();
    assert_eq!(read(&second), "b");
}

#[test]
fn a_right_to_read_that_was_taken_away_comes_back() {
    use std::os::unix::fs::PermissionsExt;
    let here = scratch();
    let file = here.file("a.txt", "a");
    let mode = || file.metadata().unwrap().permissions().mode() & 0o777;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    arrange::set_attributes(&here.window, &file, Some(0o200), None, None).unwrap();
    assert_eq!(mode(), 0o200);
    here.undo().unwrap();
    assert_eq!(mode(), 0o644);
}

#[test]
fn a_different_item_under_the_name_in_the_trash_is_never_put_back_or_deleted() {
    let here = scratch();
    let file = here.file("a.txt", "mine");
    let item = trash::trash_now(&here.window, std::slice::from_ref(&file))
        .unwrap()
        .remove(0);
    let trashed = PathBuf::from(&item.trashed_path);
    std::fs::rename(&trashed, here.root.join("taken-out.txt")).unwrap();
    std::fs::write(&trashed, "another item").unwrap();
    assert!(here.undo().is_err());
    assert!(!file.exists());
    trash::delete_trashed_now(&[item.id]);
    assert_eq!(read(&trashed), "another item");
    std::fs::remove_file(&trashed).unwrap();
}

#[test]
fn attributes_changed_since_are_left_alone() {
    use std::os::unix::fs::PermissionsExt;
    let here = scratch();
    let file = here.file("a.txt", "a");
    let mode = || file.metadata().unwrap().permissions().mode() & 0o777;
    let set =
        |mode| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
    set(0o644);
    let before = file.metadata().unwrap().modified().unwrap();
    arrange::set_attributes(&here.window, &file, Some(0o600), None, None).unwrap();
    here.undo().unwrap();
    assert_eq!(mode(), 0o644);
    assert_eq!(file.metadata().unwrap().modified().unwrap(), before);
    here.redo().unwrap();
    assert_eq!(mode(), 0o600);
    set(0o640);
    assert!(here.undo().is_err());
    assert_eq!(mode(), 0o640);
}

#[test]
fn an_item_renamed_with_its_folder_gets_both_names_back() {
    let scratch = scratch();
    let inside = scratch.file("A/x.txt", "inside");
    let folder = scratch.root.join("A");
    let rule: crate::files::power::RenameRule = serde_json::from_value(
        serde_json::json!({ "kind": "add", "text": "new ", "at": "before" }),
    )
    .unwrap();
    let paths = [folder.clone(), inside.clone()];
    let renamed = crate::files::power::rename_many(&scratch.window, &paths, &rule).unwrap();
    assert!(renamed.failed.is_empty());
    let now = scratch.root.join("new A/new x.txt");
    assert!(renamed.created.contains(&now.display().to_string()));
    assert_eq!(read(&now), "inside");
    scratch.undo().unwrap();
    assert_eq!(read(&inside), "inside");
    scratch.redo().unwrap();
    assert_eq!(read(&now), "inside");
}

#[test]
fn what_a_copy_replaced_comes_back_and_goes_again() {
    let scratch = scratch();
    let old = scratch.file("into/plan.txt", "old");
    let (trashed, _) = trash::trash_for(std::slice::from_ref(&old), WalkFor::Files);
    scratch.file("into/plan.txt", "new");
    record(
        &scratch.window,
        "Copy",
        Change::Both(
            Box::new(Change::Copied(vec![old.clone()])),
            Box::new(Change::Trashed(vec![trashed[0].id.clone()])),
        ),
    );
    scratch.undo().unwrap();
    assert_eq!(read(&old), "old");
    scratch.redo().unwrap();
    assert_eq!(read(&old), "new");
    std::fs::write(&old, "edited").unwrap();
    assert!(scratch.undo().is_err());
    assert_eq!(read(&old), "edited");
    assert_eq!(
        std::fs::read_dir(scratch.root.join("into"))
            .unwrap()
            .count(),
        1
    );
}

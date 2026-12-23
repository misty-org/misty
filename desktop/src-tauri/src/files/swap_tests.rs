use std::path::PathBuf;

use super::*;
use crate::files::files_gate;
use crate::files::trash::trashed_now;

struct Scratch {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

const ASIDE: &str = ".misty-swap-test.old";

fn scratch() -> Scratch {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("plan.md"), "old").unwrap();
    std::fs::write(root.join(".held"), "new").unwrap();
    Scratch { _dir: dir, root }
}

impl Scratch {
    fn with<T>(&self, name: &str, act: impl FnOnce(&Swap<'_>) -> T) -> T {
        let folder = files_gate::dir(&self.root, Access::Write).unwrap();
        act(&Swap {
            existing: &self.root.join(name),
            target: &folder,
            name: OsStr::new(name),
            from: &folder,
            held: OsStr::new(".held"),
            aside: aside_name("swap-test"),
            who: WalkFor::Files,
        })
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap()
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn trashed(&self) -> Vec<String> {
        let there = self.root.join("plan.md").display().to_string();
        trashed_now()
            .into_iter()
            .filter(|item| item.original_path == there)
            .map(|item| std::fs::read_to_string(item.trashed_path).unwrap())
            .collect()
    }
}

#[test]
fn the_new_one_takes_the_name_and_the_old_one_is_in_the_trash_as_where_it_was() {
    let scratch = scratch();
    scratch.with("plan.md", |swap| swap.run()).unwrap();
    assert_eq!(scratch.names(), ["plan.md"]);
    assert_eq!(scratch.read("plan.md"), "new");
    assert_eq!(scratch.trashed(), ["old"]);
}

#[test]
fn a_swap_cut_off_anywhere_goes_on_to_the_end() {
    // Set aside, and then stopped.
    let one = scratch();
    std::fs::create_dir(one.root.join(ASIDE)).unwrap();
    std::fs::rename(
        one.root.join("plan.md"),
        one.root.join(ASIDE).join("plan.md"),
    )
    .unwrap();
    // And with the new one in place, but the old one not in the Trash yet.
    let two = scratch();
    std::fs::create_dir(two.root.join(ASIDE)).unwrap();
    std::fs::rename(
        two.root.join("plan.md"),
        two.root.join(ASIDE).join("plan.md"),
    )
    .unwrap();
    std::fs::rename(two.root.join(".held"), two.root.join("plan.md")).unwrap();
    // And before anything moved but with the hidden folder made.
    let three = scratch();
    std::fs::create_dir(three.root.join(ASIDE)).unwrap();
    for scratch in [one, two, three] {
        scratch.with("plan.md", |swap| swap.run()).unwrap();
        assert_eq!(scratch.names(), ["plan.md"]);
        assert_eq!(scratch.read("plan.md"), "new");
        assert_eq!(scratch.trashed(), ["old"]);
    }
}

#[test]
fn giving_up_puts_the_old_one_back_unless_the_new_one_is_in_place() {
    let scratch = scratch();
    std::fs::create_dir(scratch.root.join(ASIDE)).unwrap();
    let aside = scratch.root.join(ASIDE).join("plan.md");
    std::fs::rename(scratch.root.join("plan.md"), &aside).unwrap();
    scratch.with("plan.md", |swap| swap.abandon());
    assert_eq!(scratch.names(), [".held", "plan.md"]);
    assert_eq!(scratch.read("plan.md"), "old");
    assert!(scratch.trashed().is_empty());

    // Something else took the name meanwhile: neither covers the other.
    std::fs::create_dir(scratch.root.join(ASIDE)).unwrap();
    std::fs::rename(scratch.root.join("plan.md"), &aside).unwrap();
    std::fs::write(scratch.root.join("plan.md"), "someone else's").unwrap();
    assert!(scratch.with("plan.md", |swap| swap.run()).is_err());
    assert_eq!(scratch.names(), [".held", "plan 2.md", "plan.md"]);
    assert_eq!(scratch.read("plan.md"), "someone else's");
    assert_eq!(scratch.read("plan 2.md"), "old");
}

#[test]
fn nothing_moves_when_the_new_one_is_gone() {
    let scratch = scratch();
    std::fs::remove_file(scratch.root.join(".held")).unwrap();
    let error = scratch.with("plan.md", |swap| swap.run()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert_eq!(scratch.names(), ["plan.md"]);
    assert_eq!(scratch.read("plan.md"), "old");
    assert!(scratch.trashed().is_empty());
}

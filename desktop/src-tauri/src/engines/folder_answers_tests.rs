use storage::store::Store;

use super::*;
use crate::files::agent_access::{allow, refuse};

struct Desk {
    _dir: tempfile::TempDir,
    root: PathBuf,
    data: rusqlite::Connection,
}

fn desk() -> Desk {
    let dir = tempfile::Builder::new()
        .prefix("misty-engine-folders-")
        .tempdir()
        .unwrap();
    let root = ::files::resolve_real_path(dir.path()).unwrap();
    let data = Store::at(root.join("misty.db")).connect().unwrap();
    Desk {
        _dir: dir,
        root,
        data,
    }
}

impl Desk {
    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn folders(&self, shared: &[&Path]) -> Folders {
        let shared = shared
            .iter()
            .map(|dir| dir.to_string_lossy().into_owned())
            .collect();
        for_agent(&self.data, "scout", &self.folder("chat"), shared).unwrap()
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn a_folder_to_change_is_handed_over_and_one_to_read_is_not() {
    let desk = desk();
    let (change, read) = (desk.folder("change"), desk.folder("read"));
    assert_eq!(desk.folders(&[]), Folders::default());
    allow(&desk.data, "scout", &change, Access::Write).unwrap();
    allow(&desk.data, "scout", &read, Access::Read).unwrap();
    allow(&desk.data, "atlas", &desk.folder("theirs"), Access::Write).unwrap();
    assert_eq!(desk.folders(&[]).dirs, [text(&change)]);
}

#[test]
fn a_closed_folder_is_never_handed_over_whoever_shared_it() {
    let desk = desk();
    let (shared, other) = (desk.folder("shared/deep"), desk.folder("other"));
    refuse(
        &desk.data,
        "scout",
        None,
        &desk.folder("shared"),
        Access::Read,
    )
    .unwrap();
    refuse(&desk.data, "scout", None, &other, Access::Write).unwrap();
    let folders = desk.folders(&[&shared, &other]);
    assert!(folders.dirs.is_empty());
    assert_eq!(folders.closed.len(), 2);
}

#[test]
fn a_closed_folder_inside_an_open_one_is_passed_on_as_closed() {
    let desk = desk();
    let (work, private) = (desk.folder("work"), desk.folder("work/private"));
    allow(&desk.data, "scout", &work, Access::Write).unwrap();
    refuse(&desk.data, "scout", None, &private, Access::Read).unwrap();
    let folders = desk.folders(&[]);
    assert_eq!(folders.dirs, [text(&work)]);
    assert_eq!(folders.closed, [(private, Access::Read)]);
}

#[test]
fn an_engine_is_never_kept_out_of_the_folder_it_works_in() {
    let desk = desk();
    refuse(&desk.data, "scout", None, &desk.root, Access::Read).unwrap();
    assert!(desk.folders(&[]).closed.is_empty());
}

#[test]
fn rules_close_reading_and_changing_or_changing_alone() {
    let closed = [
        (PathBuf::from("/a/b[1]"), Access::Read),
        (PathBuf::from("/c"), Access::Write),
    ];
    let rules = deny_rules(&closed, super::super::transcripts::rule_path);
    assert_eq!(
        rules,
        [
            "Read(//a/b\\[1\\]/**)",
            "Edit(//a/b\\[1\\]/**)",
            "Edit(//c/**)"
        ]
    );
}

#[test]
fn what_an_engine_asks_about_is_checked_against_the_answers_now() {
    let desk = desk();
    let (chat, shut) = (desk.folder("chat"), desk.folder("shut"));
    let asks = |kind| {
        let reach = Reach::load(&desk.data, "scout", "", Some(chat.clone())).unwrap();
        let paths = Touches::Paths(vec![text(&shut.join("a.txt"))]);
        refusal(&reach, kind, &paths, &chat)
    };
    assert_eq!(asks(RequestKind::FileRead), None);
    refuse(&desk.data, "scout", None, &shut, Access::Write).unwrap();
    assert_eq!(asks(RequestKind::FileRead), None);
    assert!(asks(RequestKind::FileChange).is_some());
    refuse(&desk.data, "scout", None, &shut, Access::Read).unwrap();
    assert!(asks(RequestKind::FileRead).is_some());
}

#[test]
fn a_folder_taken_back_no_longer_counts_for_an_open_engine() {
    let desk = desk();
    let (chat, given) = (desk.folder("chat"), desk.folder("given"));
    let grant = allow(&desk.data, "scout", &given, Access::Write).unwrap();
    let roots = [chat.clone(), desk.folder("attached"), given.clone()];
    let left = || still_given(&desk.data, "scout", &roots).unwrap();
    assert_eq!(left(), roots);
    allow(&desk.data, "scout", &given, Access::Read).unwrap();
    assert_eq!(left(), roots);
    file_grants::revoke_on(&desk.data, &grant.id, 1).unwrap();
    assert_eq!(left(), roots[..2]);
}

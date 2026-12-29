use serde_json::json;
use misty_core::storage::store::Store;

use super::*;
use crate::files::agent_access::{allow, refuse};

struct Desk {
    _dir: tempfile::TempDir,
    root: PathBuf,
    data: rusqlite::Connection,
}

fn desk() -> Desk {
    let dir = tempfile::Builder::new()
        .prefix("misty-plan-")
        .tempdir()
        .unwrap();
    let root = misty_core::files::resolve_real_path(dir.path()).unwrap();
    let data = Store::at(root.join("misty.db")).connect().unwrap();
    Desk {
        _dir: dir,
        root,
        data,
    }
}

impl Desk {
    fn file(&self, name: &str) -> String {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "a").unwrap();
        path.to_string_lossy().into_owned()
    }

    fn at(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn needs(&self, name: &str, input: Value) -> Result<Vec<(PathBuf, Access)>, String> {
        let reach = Reach::load(&self.data, "scout", "", None).unwrap();
        needed(&reach, &wants(name, &input)).map_err(|(_, reason)| reason)
    }
}

#[test]
fn a_file_asks_for_its_own_folder_and_a_folder_for_itself() {
    let desk = desk();
    let file = desk.file("budget/2026/a.txt");
    assert_eq!(
        desk.needs("files.read", json!({ "path": file })).unwrap(),
        [(desk.at("budget/2026"), Access::Read)]
    );
    assert_eq!(
        desk.needs("files.list", json!({ "path": desk.at("budget") }))
            .unwrap(),
        [(desk.at("budget"), Access::Read)]
    );
    assert_eq!(
        desk.needs("files.write", json!({ "path": desk.at("budget/b.txt") }))
            .unwrap(),
        [(desk.at("budget"), Access::Write)]
    );
    let edit = json!({ "path": file, "oldText": "a", "newText": "b" });
    assert_eq!(
        desk.needs("files.edit", edit).unwrap(),
        [(desk.at("budget/2026"), Access::Write)]
    );
}

#[test]
fn one_question_when_one_folder_covers_the_call() {
    let desk = desk();
    let (a, b) = (desk.file("budget/a.txt"), desk.file("budget/2026/b.txt"));
    let input = json!({ "paths": [a, b], "to": desk.at("budget") });
    assert_eq!(
        desk.needs("files.copy", input).unwrap(),
        [(desk.at("budget"), Access::Write)]
    );
    let input = json!({ "from": a, "to": desk.at("budget/2026/a.txt") });
    assert_eq!(
        desk.needs("files.move", input).unwrap(),
        [(desk.at("budget"), Access::Write)]
    );
    // Folders side by side are asked for one by one, never as the folder around them.
    let c = desk.file("notes/c.txt");
    assert_eq!(
        desk.needs(
            "files.copy",
            json!({ "paths": [c], "to": desk.at("budget") })
        )
        .unwrap(),
        [
            (desk.at("budget"), Access::Write),
            (desk.at("notes"), Access::Read)
        ]
    );
}

#[test]
fn a_call_asks_for_what_it_makes_beside_the_item() {
    let desk = desk();
    let zip = desk.file("in/a.zip");
    desk.file("in/sub/a.txt");
    let whole = [(desk.at("in"), Access::Write)];
    assert_eq!(
        desk.needs(
            "files.rename",
            json!({ "path": desk.at("in/sub"), "name": "new" })
        )
        .unwrap(),
        whole
    );
    assert_eq!(
        desk.needs("files.extract", json!({ "path": zip })).unwrap(),
        whole
    );
    assert_eq!(
        desk.needs("files.zip", json!({ "paths": [desk.at("in/sub")] }))
            .unwrap(),
        whole
    );
}

#[test]
fn nothing_is_asked_for_what_was_answered() {
    let desk = desk();
    let file = desk.file("budget/a.txt");
    allow(&desk.data, "scout", &desk.at("budget"), Access::Read).unwrap();
    assert!(desk
        .needs("files.read", json!({ "path": file }))
        .unwrap()
        .is_empty());
    assert_eq!(
        desk.needs("files.write", json!({ "path": file })).unwrap(),
        [(desk.at("budget"), Access::Write)]
    );
    refuse(&desk.data, "scout", &desk.at("budget"), Access::Write).unwrap();
    let refused = desk
        .needs("files.write", json!({ "path": file }))
        .unwrap_err();
    assert!(refused.contains("may not change files in"), "{refused}");
}

#[test]
fn one_closed_path_stops_the_call_before_any_question() {
    let desk = desk();
    let (open, shut) = (desk.file("open/a.txt"), desk.file("shut/b.txt"));
    refuse(&desk.data, "scout", &desk.at("shut"), Access::Read).unwrap();
    assert!(desk
        .needs(
            "files.copy",
            json!({ "paths": [open, shut], "to": desk.at("open") })
        )
        .is_err());
    // Also when it is somewhere inside what the call takes.
    allow(&desk.data, "scout", &desk.root, Access::Write).unwrap();
    let whole = desk.needs("files.trash", json!({ "path": desk.root }));
    assert!(whole.unwrap_err().contains("is inside"));
}

#[test]
fn a_question_names_where_a_link_leads() {
    let desk = desk();
    desk.file("outside/a.txt");
    std::fs::create_dir(desk.at("given")).unwrap();
    std::os::unix::fs::symlink(desk.at("outside"), desk.at("given/out")).unwrap();
    allow(&desk.data, "scout", &desk.at("given"), Access::Read).unwrap();
    assert_eq!(
        desk.needs("files.read", json!({ "path": desk.at("given/out/a.txt") }))
            .unwrap(),
        [(desk.at("outside"), Access::Read)]
    );
}

#[test]
fn a_link_that_is_moved_is_the_item_and_not_what_it_points_to() {
    let desk = desk();
    desk.file("outside/a.txt");
    std::fs::create_dir(desk.at("given")).unwrap();
    std::os::unix::fs::symlink(desk.at("outside"), desk.at("given/out")).unwrap();
    allow(&desk.data, "scout", &desk.at("given"), Access::Write).unwrap();
    let trash = desk.needs("files.trash", json!({ "path": desk.at("given/out") }));
    assert!(trash.unwrap().is_empty());
}

#[test]
fn some_places_are_refused_without_asking() {
    let desk = desk();
    let home = dirs::home_dir().unwrap();
    for path in [
        PathBuf::from("/"),
        PathBuf::from("/Users"),
        PathBuf::from("/Volumes"),
        PathBuf::from("/Volumes/Work"),
        PathBuf::from("/etc"),
        home.clone(),
        home.join("notes-not-there.txt"),
        home.join(".ssh/id_ed25519"),
        home.join("Library/Keychains/login.keychain-db"),
        home.join("Library/Mail/a"),
        desk.at("project/.env"),
    ] {
        let refused = desk.needs("files.read", json!({ "path": path }));
        assert!(refused.is_err(), "{}", path.display());
    }
    desk.file("p/a.txt");
    let instructions = desk.needs("files.write", json!({ "path": desk.at("p/AGENTS.md") }));
    assert!(instructions.unwrap_err().contains("agents.md"));
}

#[test]
fn a_call_that_needs_many_folders_is_told_so() {
    let desk = desk();
    let paths: Vec<String> = (0..=FOLDERS_MOST)
        .map(|n| desk.file(&format!("f{n}/a.txt")))
        .collect();
    let refused = desk.needs("files.tag", json!({ "paths": paths, "tags": [] }));
    assert!(refused.unwrap_err().contains("too many to ask about"));
}

#[test]
fn a_call_without_its_paths_asks_nothing() {
    for name in ["files.read", "files.move", "files.search_content"] {
        assert!(wants(name, &json!({})).is_empty(), "{name}");
    }
}

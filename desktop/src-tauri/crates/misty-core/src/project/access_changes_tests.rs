//! What another computer's page asks for, in real folders and repositories.

use serde_json::{json, Value};

use super::*;
use crate::project::test_repo::TestRepo;

fn ask(root: &Path, request: Value) -> Result<Value, String> {
    let request = serde_json::from_value(request).unwrap();
    let root = root.canonicalize().unwrap();
    let answer = LocalProjectAccess::new(root).execute(request)?;
    Ok(serde_json::to_value(answer).unwrap()["data"].take())
}

fn change(root: &Path, change: Value) -> Result<Value, String> {
    ask(root, json!({ "op": "changeItems", "change": change }))
}

fn listed(root: &Path, name: &str) -> Value {
    let entries = ask(root, json!({ "op": "listDir" })).unwrap();
    let entry = entries.as_array().unwrap().iter();
    let entry = entry.filter(|entry| entry["name"] == name).next().unwrap();
    entry["mutationRevision"].clone()
}

#[test]
fn a_change_answers_with_what_undoes_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let made = change(
        root,
        json!({ "action": "createFile", "relative": "new.txt" }),
    )
    .unwrap();
    assert_eq!(made, listed(root, "new.txt"));
    let undo = json!({
        "action": "undoCreate", "relative": "new.txt", "expected": made, "directory": false,
    });

    std::fs::write(root.join("new.txt"), "typed since").unwrap();
    assert!(change(root, undo).is_err(), "it holds text now");
    assert!(root.join("new.txt").exists());

    let renamed = change(
        root,
        json!({
            "action": "rename", "relative": "new.txt", "name": "old.txt",
            "expected": listed(root, "new.txt"),
        }),
    )
    .unwrap();
    assert_eq!(renamed, listed(root, "old.txt"));
    let back = |expected: &Value| {
        json!({
            "action": "rename", "relative": "old.txt", "name": "new.txt", "expected": expected,
        })
    };
    std::fs::write(root.join("old.txt"), "changed after the rename").unwrap();
    assert!(change(root, back(&renamed)).is_err());
    change(root, back(&listed(root, "old.txt"))).unwrap();

    let copy = json!({
        "action": "duplicate", "relative": "new.txt", "expected": listed(root, "new.txt"),
    });
    change(root, copy.clone()).unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("new copy.txt")).unwrap(),
        "changed after the rename"
    );

    std::fs::create_dir(root.join("folder")).unwrap();
    let moved = change(
        root,
        json!({
            "action": "move",
            "items": [{ "relative": "new.txt", "expected": listed(root, "new.txt") }],
            "destination": "folder",
            "destinationExpected": listed(root, "folder"),
        }),
    )
    .unwrap();
    assert!(moved["error"].is_null() && moved["revisions"][0].is_string());
    assert!(root.join("folder/new.txt").exists());
}

#[test]
fn a_change_stays_in_the_open_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir_all(dir.path().join("outside")).unwrap();
    std::fs::create_dir(&root).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path().join("outside"), root.join("link")).unwrap();
    for relative in ["../outside/a", "/a", "link/a", ".git/a", "a/../../b"] {
        let make = json!({ "action": "createFile", "relative": relative });
        assert!(change(&root, make).is_err(), "{relative}");
    }
    assert_eq!(
        std::fs::read_dir(dir.path().join("outside"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn a_linked_project_inside_stays_where_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("group/app")).unwrap();
    let rename = json!({
        "op": "changeItems",
        "change": {
            "action": "rename", "relative": "group", "name": "other",
            "expected": listed(&root, "group"),
        },
    });
    let access = LocalProjectAccess::new(&root).with_linked(vec![root.join("group/app")]);
    assert!(access
        .execute(serde_json::from_value(rename).unwrap())
        .is_err());
    assert!(root.join("group/app").exists());
}

fn conflicted() -> TestRepo {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "side"]);
    repo.commit("file.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    repo.commit("file.txt", "main\n", "main");
    repo
}

#[test]
fn a_conflicting_pick_is_resolved_and_continued() {
    let repo = conflicted();
    let root = repo.path();
    let side = repo.git(&["rev-parse", "side"]);
    let state = || ask(root, json!({ "op": "gitCommitState" })).unwrap();
    let act = |expected: Value, change: Value| {
        ask(
            root,
            json!({ "op": "gitCommitAction", "expected": expected, "change": change }),
        )
    };
    let pick = json!({ "action": "cherryPick", "sha": side });
    assert_eq!(act(state(), pick.clone()).unwrap(), "conflict");
    act(state(), json!({ "action": "abort" })).unwrap();
    assert_eq!(repo.read("file.txt"), "main\n");
    assert_eq!(act(state(), pick).unwrap(), "conflict");

    let look = || ask(root, json!({ "op": "gitConflict", "path": "file.txt" }));
    let resolve = |expected: &Value, resolution: Value| {
        ask(
            root,
            json!({
                "op": "gitResolveConflict", "path": "file.txt",
                "expected": expected, "resolution": resolution,
            }),
        )
    };
    let seen = look().unwrap();
    assert_eq!(seen["kind"], "both_modified");
    repo.write("file.txt", "<<<<<<< changed since\n");
    let save = json!({ "action": "save", "content": "both\n" });
    assert!(resolve(&seen["revision"], save.clone()).is_err());

    let saved = resolve(&look().unwrap()["revision"], save).unwrap();
    let marked = resolve(&saved["revision"], json!({ "action": "mark_resolved" })).unwrap();
    assert!(marked.is_null());
    assert!(look().is_err());
    let expected = state();
    assert_eq!(expected["paused"]["canContinue"], true);
    assert_eq!(
        act(expected, json!({ "action": "continue" })).unwrap(),
        "applied"
    );
    assert_eq!(repo.read("file.txt"), "both\n");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

#[test]
fn finds_shows_and_copies_items_without_leaving_the_open_projects() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let [root, beside, closed] = ["app", "beside", "closed"].map(|name| {
        let folder = base.join(name);
        std::fs::create_dir_all(folder.join("site")).unwrap();
        std::fs::write(folder.join("site/page.html"), "<img src=\"dot.png\">").unwrap();
        std::fs::write(folder.join("site/dot.png"), [1]).unwrap();
        folder
    });
    let found = ask(&root, json!({ "op": "findFiles", "query": "site page" })).unwrap();
    assert_eq!(found[0]["relative"], "site/page.html");
    let shown = |relative: &str| ask(&root, json!({ "op": "htmlPreview", "relative": relative }));
    let page = shown("site/page.html").unwrap();
    assert!(page["text"].as_str().unwrap().contains("data:image/png"));
    assert!(shown("../beside/site/page.html").is_err());

    let access = LocalProjectAccess::new(&root).with_linked(vec![beside.clone()]);
    let copy = |from: &Path| {
        access.execute(ProjectRequest::CopyItem {
            from: from.to_str().unwrap().into(),
            to: "site".into(),
        })
    };
    copy(&beside.join("site/page.html")).unwrap();
    copy(&root.join("site/dot.png")).unwrap();
    assert!(root.join("site/page copy.html").exists());
    assert!(root.join("site/dot copy.png").exists());
    assert!(copy(&closed.join("site/page.html")).is_err());
    assert!(copy(&beside.join("../closed/site/page.html")).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&closed, beside.join("way")).unwrap();
        assert!(copy(&beside.join("way/site/page.html")).is_err());
    }
}

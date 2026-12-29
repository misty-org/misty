use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use tauri::{test::MockRuntime, Manager};

use super::*;

const WINDOW: &str = "window-ops-tests";

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("misty-ops-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

fn call(name: &str, input: Value) -> Result<Value, String> {
    misty_core::files::ops::call(name, input, &OpContext::person(WINDOW))
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

#[test]
fn a_folder_is_listed_described_and_read() {
    let (_dir, root) = scratch();
    std::fs::write(root.join("a.txt"), b"hello").unwrap();
    std::fs::write(root.join(".secret"), b"x").unwrap();
    let listed = call("files.list", json!({ "path": text(&root) })).unwrap();
    assert_eq!(listed["entries"].as_array().unwrap().len(), 1);
    let all = call("files.list", json!({ "path": text(&root), "hidden": true })).unwrap();
    assert_eq!(all["entries"].as_array().unwrap().len(), 2);
    assert!(call("files.list", json!({ "path": text(&root.join("none")) })).is_err());

    let info = call("files.info", json!({ "path": text(&root.join("a.txt")) })).unwrap();
    assert_eq!(info["entry"]["name"], "a.txt");
    let head = call(
        "files.read_head",
        json!({ "path": text(&root.join("a.txt")), "limit": 3 }),
    )
    .unwrap();
    assert_eq!(head["text"], "hel");
    assert_eq!(head["truncated"], true);

    let sum = call(
        "files.checksum",
        json!({ "path": text(&root.join("a.txt")) }),
    )
    .unwrap();
    assert_eq!(sum.as_str().unwrap().len(), 64);
    let media = call("files.media", json!({ "path": text(&root.join("a.txt")) })).unwrap();
    assert!(media.is_null());
    let free = call("files.free_space", json!({ "path": text(&root) })).unwrap();
    assert!(free["total"].as_u64().unwrap() > 0);
    assert!(call("files.nothing", json!({})).is_err());
    assert!(call("files.list", json!({ "wrong": 1 })).is_err());
}

#[test]
fn items_are_made_renamed_duplicated_and_arranged() {
    let (_dir, root) = scratch();
    let folder = call(
        "files.create_folder",
        json!({ "dir": text(&root), "name": "Made" }),
    )
    .unwrap();
    assert_eq!(folder["name"], "Made");
    let file = call(
        "files.create_file",
        json!({ "dir": text(&root.join("Made")), "name": "note.txt" }),
    )
    .unwrap();
    assert_eq!(file["name"], "note.txt");
    let renamed = call(
        "files.rename",
        json!({ "path": text(&root.join("Made/note.txt")), "name": "renamed.txt" }),
    )
    .unwrap();
    assert_eq!(renamed["name"], "renamed.txt");
    let copies = call(
        "files.duplicate",
        json!({ "paths": [text(&root.join("Made/renamed.txt"))] }),
    )
    .unwrap();
    assert_eq!(copies.as_array().unwrap().len(), 1);

    std::fs::create_dir_all(root.join("Other")).unwrap();
    std::fs::write(root.join("Other/renamed.txt"), b"there").unwrap();
    let conflicts = call(
        "files.conflicts",
        json!({ "sources": [text(&root.join("Made/renamed.txt"))], "dir": text(&root.join("Other")) }),
    )
    .unwrap();
    assert_eq!(conflicts.as_array().unwrap().len(), 1);

    let rule = json!({ "kind": "replace", "find": "renamed", "replace": "final" });
    let preview = call(
        "files.rename_preview",
        json!({ "paths": [text(&root.join("Made/renamed.txt"))], "rule": rule }),
    )
    .unwrap();
    assert_eq!(preview.as_array().unwrap().len(), 1);
    let done = call(
        "files.rename_many",
        json!({ "paths": [text(&root.join("Made/renamed.txt"))], "rule": rule }),
    )
    .unwrap();
    assert!(done["failed"].as_array().unwrap().is_empty());
    assert!(root.join("Made/final.txt").exists());

    let organize = call(
        "files.organize_plan",
        json!({ "dir": text(&root.join("Made")), "by": "extension", "period": "year" }),
    )
    .unwrap();
    assert!(organize["moves"].is_array());
    assert!(call("files.flatten_plan", json!({ "dir": text(&root) })).unwrap()["moves"].is_array());
    std::fs::create_dir_all(root.join("Other")).unwrap();
    assert!(call(
        "files.merge_plan",
        json!({ "from": text(&root.join("Made")), "into": text(&root.join("Other")), "policy": "keep-both" }),
    )
    .unwrap()["moves"]
    .is_array());
    let attributes = call(
        "files.set_attributes",
        json!({ "path": text(&root.join("Made/final.txt")), "modifiedMs": 1_600_000_000_000i64 }),
    )
    .unwrap();
    assert_eq!(attributes["modifiedMs"], 1_600_000_000_000i64);

    let state = call("files.undo_state", json!({})).unwrap();
    assert!(state.is_object());
    let _ = call("files.undo", json!({}));
    let _ = call("files.redo", json!({}));
}

#[test]
fn work_on_the_background_queue_waits_for_files_to_start() {
    let (_dir, root) = scratch();
    for (name, input) in [
        ("files.folder_size", json!({ "path": text(&root) })),
        ("files.size_tree", json!({ "path": text(&root) })),
        ("files.duplicates", json!({ "dir": text(&root) })),
    ] {
        if super::super::app().is_err() {
            assert_eq!(call(name, input).unwrap_err(), "Files hasn't started yet.");
        }
    }
}

#[tokio::test]
async fn only_a_profile_window_runs_an_operation() {
    let (_dir, root) = scratch();
    std::fs::write(root.join("a.txt"), b"a").unwrap();
    let app = tauri::test::mock_app();
    for label in ["window-6", "settings"] {
        tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
            .build()
            .unwrap();
    }
    let person: tauri::Webview<MockRuntime> = app.get_webview("window-6").unwrap();
    let other: tauri::Webview<MockRuntime> = app.get_webview("settings").unwrap();
    let listed = files_op(
        person,
        "files.list".into(),
        json!({ "path": text(&root) }),
        None,
    )
    .await
    .unwrap();
    assert_eq!(listed["entries"].as_array().unwrap().len(), 1);
    assert!(files_op(
        other,
        "files.list".into(),
        json!({ "path": text(&root) }),
        None
    )
    .await
    .is_err());
}

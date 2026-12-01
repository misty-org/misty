use std::path::Path;

use super::*;

fn folder() -> tempfile::TempDir {
    file_access::disk::allow_disk();
    tempfile::Builder::new()
        .prefix("misty-agent-tools-")
        .tempdir()
        .unwrap()
}

fn put(path: &Path, body: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, body).unwrap();
}

fn at(path: &Path) -> String {
    path.display().to_string()
}

fn matched_paths(found: &Value) -> Vec<String> {
    let mut paths: Vec<String> = found["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["path"].as_str().unwrap().to_owned())
        .collect();
    paths.sort();
    paths
}

fn write_now(input: Value) -> Result<Value, String> {
    write_attaching(&input, || {})
}

#[test]
fn stat_names_a_file_s_hash_and_a_missing_one_as_absent() {
    let dir = folder();
    let file = dir.path().join("notes.md");
    put(&file, b"hello");

    let found = stat(&json!({ "path": at(&file) })).unwrap();
    assert_eq!(found["kind"], "file");
    assert_eq!(found["size"], 5);
    assert_eq!(
        found["contentHash"],
        blake3::hash(b"hello").to_hex().to_string()
    );
    assert!(found["revision"].as_str().unwrap().starts_with("5:"));

    let missing = stat(&json!({ "path": at(&dir.path().join("gone.md")) })).unwrap();
    assert_eq!(missing["kind"], "absent");

    let before = stat(&json!({ "path": at(dir.path()) })).unwrap();
    assert_eq!(before["kind"], "folder");
    put(&dir.path().join("more.txt"), b"x");
    let after = stat(&json!({ "path": at(dir.path()) })).unwrap();
    assert_ne!(
        before["contentHash"], after["contentHash"],
        "a folder's hash changes with what it holds"
    );
    assert!(stat(&json!({ "path": "relative/path" })).is_err());
}

#[cfg(unix)]
#[test]
fn a_link_is_named_by_where_it_points() {
    let dir = folder();
    put(&dir.path().join("target.txt"), b"t");
    std::os::unix::fs::symlink("target.txt", dir.path().join("link")).unwrap();
    let state = state_of(&dir.path().join("link")).unwrap().unwrap();
    assert_eq!(state.kind, "symlink");
    assert_eq!(
        state.content_hash.unwrap(),
        blake3::hash(b"target.txt").to_hex().to_string()
    );
}

#[test]
fn reading_by_bytes_pages_through_a_file() {
    let dir = folder();
    let file = dir.path().join("log.txt");
    put(&file, b"0123456789");

    let first = read(&json!({ "path": at(&file), "length": 4 })).unwrap();
    assert_eq!(first["text"], "0123");
    assert_eq!(first["nextOffset"], 4);
    assert_eq!(first["eof"], false);
    let last = read(&json!({ "path": at(&file), "offset": 8, "length": 4 })).unwrap();
    assert_eq!(last["text"], "89");
    assert_eq!(last["eof"], true);
    assert!(last["nextOffset"].is_null());
    let past = read(&json!({ "path": at(&file), "offset": 99 })).unwrap();
    assert_eq!(past["offset"], 10);

    let picture = dir.path().join("dot.bin");
    put(&picture, &[0, 159, 146, 150]);
    let binary = read(&json!({ "path": at(&picture) })).unwrap();
    assert_eq!(binary["encoding"], "base64");
    assert_eq!(binary["text"], "AJ+Slg==");

    let error = read(&json!({ "path": at(dir.path()) })).unwrap_err();
    assert!(error.contains("is a folder"), "{error}");
    assert!(read(&json!({ "path": at(&dir.path().join("none")) })).is_err());
}

#[test]
fn reading_by_lines_says_where_to_go_on() {
    let dir = folder();
    let file = dir.path().join("poem.txt");
    put(&file, b"one\ntwo\nthree\nfour\n");

    let middle = read(&json!({ "path": at(&file), "startLine": 2, "lineCount": 2 })).unwrap();
    assert_eq!(middle["text"], "two\nthree\n");
    assert_eq!(middle["nextLine"], 4);
    assert_eq!(middle["eof"], false);

    let end = read(&json!({ "path": at(&file), "startLine": 4, "lineCount": 5 })).unwrap();
    assert_eq!(end["text"], "four\n");
    assert_eq!(end["eof"], true);
    assert!(end["nextLine"].is_null());

    let capped = read(&json!({ "path": at(&file), "startLine": 1, "maxBytes": 5 })).unwrap();
    assert_eq!(capped["text"], "one\n");
    assert_eq!(capped["truncated"], true);

    let long = dir.path().join("long.txt");
    put(&long, b"a very long first line\nnext\n");
    let none = read(&json!({ "path": at(&long), "startLine": 1, "maxBytes": 3 })).unwrap();
    assert_eq!(none["text"], "");
    assert_eq!(none["nextOffset"], 0);
    assert_eq!(none["truncated"], true);
}

#[test]
fn glob_finds_by_pattern_and_respects_gitignore_and_hidden() {
    let dir = folder();
    let root = dir.path();
    put(&root.join("src/main.rs"), b"fn main() {}");
    put(&root.join("src/lib.rs"), b"");
    put(&root.join("build/out.rs"), b"");
    put(&root.join(".hidden/secret.rs"), b"");
    put(&root.join("node_modules/pkg/index.rs"), b"");
    put(&root.join(".gitignore"), b"build/\n");

    let found = glob(&json!({ "path": at(root), "pattern": "*.rs" })).unwrap();
    assert_eq!(
        matched_paths(&found),
        vec![".hidden/secret.rs", "src/lib.rs", "src/main.rs"]
    );
    assert_eq!(found["complete"], true);

    let visible = glob(&json!({ "path": at(root), "pattern": "*.rs", "hidden": false })).unwrap();
    assert_eq!(matched_paths(&visible), vec!["src/lib.rs", "src/main.rs"]);

    let everything =
        glob(&json!({ "path": at(root), "pattern": "*.rs", "gitignore": false, "hidden": false }))
            .unwrap();
    assert!(matched_paths(&everything).contains(&"build/out.rs".to_owned()));

    let limited = glob(&json!({ "path": at(root), "pattern": "*.rs", "limit": 1 })).unwrap();
    assert_eq!(limited["matches"].as_array().unwrap().len(), 1);
    assert_eq!(limited["complete"], false);

    let folders = glob(&json!({ "path": at(root), "pattern": "src/" })).unwrap();
    assert_eq!(folders["matches"][0]["kind"], "folder");
}

#[test]
fn grep_finds_lines_by_what_they_say() {
    let dir = folder();
    let root = dir.path();
    put(&root.join("a.md"), b"Hello world\nnothing\nhello again\n");
    put(&root.join("b.txt"), b"HELLO there\n");
    put(&root.join("c.bin"), b"\0hello inside binary\n");
    put(&root.join(".secret/d.md"), b"hello hidden\n");

    let exact = grep(&json!({ "path": at(root), "pattern": "hello" })).unwrap();
    let mut lines: Vec<(String, u64)> = exact["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            (
                one["path"].as_str().unwrap().to_owned(),
                one["line"].as_u64().unwrap(),
            )
        })
        .collect();
    lines.sort();
    assert_eq!(lines, vec![("a.md".to_owned(), 3)]);

    let loose =
        grep(&json!({ "path": at(root), "pattern": "hello", "caseInsensitive": true })).unwrap();
    assert_eq!(matched_paths(&loose), vec!["a.md", "a.md", "b.txt"]);

    let only_md = grep(&json!({
        "path": at(root), "pattern": "hello", "caseInsensitive": true, "glob": "*.md", "hidden": true,
    }))
    .unwrap();
    assert_eq!(
        matched_paths(&only_md),
        vec![".secret/d.md", "a.md", "a.md"]
    );

    let literal =
        grep(&json!({ "path": at(root), "pattern": "world\n", "literal": true })).unwrap();
    assert_eq!(literal["matches"].as_array().unwrap().len(), 1);

    let single = grep(&json!({ "path": at(&root.join("b.txt")), "pattern": "there" })).unwrap();
    assert_eq!(single["matches"][0]["path"], "b.txt");

    let limited = grep(&json!({
        "path": at(root), "pattern": "hello", "caseInsensitive": true, "limit": 1,
    }))
    .unwrap();
    assert_eq!(limited["complete"], false);

    assert!(grep(&json!({ "path": at(root), "pattern": "(" }))
        .unwrap_err()
        .starts_with("That pattern doesn't read"));
}

#[test]
fn a_new_file_is_written_and_an_existing_one_needs_what_was_read() {
    let _serial = crate::files::versions::tests::serial();
    let dir = folder();
    let file = dir.path().join("plan.md");

    let made = write_now(json!({ "path": at(&file), "content": "first" })).unwrap();
    assert_eq!(made["conflict"], false);
    assert_eq!(made["keptAsVersion"], false);
    assert_eq!(std::fs::read(&file).unwrap(), b"first");

    let blind = write_now(json!({ "path": at(&file), "content": "second" })).unwrap_err();
    assert!(blind.contains("is already there"), "{blind}");
    let wrong = write_now(json!({
        "path": at(&file), "content": "second", "expect": { "contentHash": "nope" },
    }))
    .unwrap_err();
    assert!(wrong.starts_with("stale:"), "{wrong}");
    assert_eq!(std::fs::read(&file).unwrap(), b"first");

    let hash = stat(&json!({ "path": at(&file) })).unwrap()["contentHash"].clone();
    let replaced = write_now(json!({
        "path": at(&file), "content": "second", "expect": { "contentHash": hash },
    }))
    .unwrap();
    assert_eq!(replaced["keptAsVersion"], true);
    assert_eq!(replaced["replacedToTrash"], false);
    assert_eq!(std::fs::read(&file).unwrap(), b"second");
    let versions = crate::files::versions::list(&file);
    assert!(versions.iter().any(|version| version.who == "agent"));

    let staged: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(staged.is_empty(), "no staged bytes are left behind");
}

#[test]
fn a_byte_range_rewrites_only_its_part() {
    let _serial = crate::files::versions::tests::serial();
    let dir = folder();
    let file = dir.path().join("data.bin");
    put(&file, b"0123456789");
    let revision = stat(&json!({ "path": at(&file) })).unwrap()["revision"].clone();

    write_now(json!({
        "path": at(&file), "content": "QUJD", "encoding": "base64", "offset": 3,
        "expect": { "revision": revision },
    }))
    .unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"012ABC6789");

    let revision = stat(&json!({ "path": at(&file) })).unwrap()["revision"].clone();
    let past = write_now(json!({
        "path": at(&file), "content": "x", "offset": 99, "expect": { "revision": revision },
    }))
    .unwrap_err();
    assert!(past.contains("past the end"), "{past}");

    let absent = write_now(json!({
        "path": at(&dir.path().join("none.bin")), "content": "x", "offset": 0,
    }))
    .unwrap_err();
    assert!(absent.contains("isn't there"), "{absent}");
}

#[test]
fn what_a_write_carries_is_checked_first() {
    let dir = folder();
    let file = dir.path().join("x.txt");
    assert!(write_now(json!({ "path": at(&file) }))
        .unwrap_err()
        .starts_with("Say content"));
    assert!(
        write_now(json!({ "path": at(&file), "content": "@@", "encoding": "base64" }))
            .unwrap_err()
            .starts_with("That content isn't base64")
    );
    let error = write_now(json!({ "path": at(dir.path()), "content": "x" })).unwrap_err();
    assert!(error.contains("isn't a file"), "{error}");
    assert!(!file.exists());
}

use std::path::Path;

use super::*;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-arrange-")
        .tempdir()
        .unwrap()
}

fn write(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, body).unwrap();
}

fn set_modified(path: &Path, ms: i64) {
    let (folder, name) = files_gate::parent(path, Access::Write).unwrap();
    folder
        .set_attributes(
            &name,
            &Attributes {
                mode: None,
                modified: Some(UNIX_EPOCH + Duration::from_millis(ms as u64)),
                hidden: None,
            },
        )
        .unwrap();
}

fn moves_of(plan: &Plan) -> Vec<(String, String, String, bool)> {
    let mut moves: Vec<_> = plan
        .moves
        .iter()
        .map(|planned| {
            (
                Path::new(&planned.from)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                Path::new(&planned.to)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                planned.name.clone(),
                planned.replace,
            )
        })
        .collect();
    moves.sort();
    moves
}

#[test]
fn organizing_by_kind_and_extension_names_each_file_s_folder() {
    let root = scratch();
    let dir = root.path();
    for name in ["a.JPG", "b.pdf", "c.mp3", "d", ".hidden.txt"] {
        write(&dir.join(name), "x");
    }
    std::fs::create_dir_all(dir.join("Folder")).unwrap();

    let by_kind = organize_plan(dir, OrganizeBy::Kind, Period::Year).unwrap();
    assert_eq!(
        moves_of(&by_kind),
        vec![
            ("a.JPG".into(), "Pictures".into(), "a.JPG".into(), false),
            ("b.pdf".into(), "Documents".into(), "b.pdf".into(), false),
            ("c.mp3".into(), "Audio".into(), "c.mp3".into(), false),
            ("d".into(), "Other".into(), "d".into(), false),
        ]
    );

    let by_extension = organize_plan(dir, OrganizeBy::Extension, Period::Year).unwrap();
    let folders: Vec<String> = moves_of(&by_extension)
        .into_iter()
        .map(|(_, folder, _, _)| folder)
        .collect();
    assert_eq!(folders, vec!["JPG", "PDF", "MP3", "No extension"]);
}

#[test]
fn organizing_by_date_uses_the_modified_time() {
    let root = scratch();
    let dir = root.path();
    write(&dir.join("old.txt"), "x");
    write(&dir.join("photo.jpg"), "not really a picture");
    let ms = 1_577_880_000_000;
    set_modified(&dir.join("old.txt"), ms);
    set_modified(&dir.join("photo.jpg"), ms);

    let plan = organize_plan(dir, OrganizeBy::Modified, Period::Month).unwrap();
    let expected = dated(ms, Period::Month, true);
    assert!(plan
        .moves
        .iter()
        .all(|planned| planned.to == dir.join(&expected).display().to_string()));

    let taken = organize_plan(dir, OrganizeBy::Taken, Period::Year).unwrap();
    let photo = taken
        .moves
        .iter()
        .find(|planned| planned.name == "photo.jpg")
        .unwrap();
    assert_eq!(
        photo.to,
        dir.join(dated(ms, Period::Year, true))
            .display()
            .to_string(),
        "a picture with no date inside falls back to when it changed"
    );
}

/// The start of a JPEG whose details say when it was taken, and nothing else.
fn picture_taken(when: &str) -> Vec<u8> {
    let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x32\0\x02\0\0\0\x14\0\0\0\x1a\0\0\0\0".to_vec();
    tiff.extend(when.as_bytes());
    tiff.push(0);
    let length = u16::try_from(tiff.len() + 8).unwrap();
    let mut bytes = b"\xff\xd8\xff\xe1".to_vec();
    bytes.extend(length.to_be_bytes());
    bytes.extend(b"Exif\0\0");
    bytes.extend(tiff);
    bytes.extend(b"\xff\xd9");
    bytes
}

#[test]
fn organizing_by_when_it_was_taken_reads_the_picture() {
    let root = scratch();
    let dir = root.path();
    std::fs::write(dir.join("beach.jpg"), picture_taken("2015:06:20 12:00:00")).unwrap();
    let taken = organize_plan(dir, OrganizeBy::Taken, Period::Year).unwrap();
    assert_eq!(taken.moves[0].to, dir.join("2015").display().to_string());
    let modified = organize_plan(dir, OrganizeBy::Modified, Period::Year).unwrap();
    assert_ne!(modified.moves[0].to, taken.moves[0].to);
}

#[test]
fn flattening_keeps_both_names_on_a_clash_and_trashes_emptied_folders_after() {
    let root = scratch();
    let dir = root.path();
    write(&dir.join("notes.txt"), "top");
    write(&dir.join("A/notes.txt"), "a");
    write(&dir.join("A/deep/notes.txt"), "deep");
    write(&dir.join("B/photo.jpg"), "b");
    write(&dir.join(".git/config"), "hidden");

    let plan = flatten_plan(dir).unwrap();

    let mut names: Vec<String> = plan.moves.iter().map(|m| m.name.clone()).collect();
    names.sort();
    assert_eq!(names, vec!["notes 2.txt", "notes 3.txt", "photo.jpg"]);
    assert!(plan
        .moves
        .iter()
        .all(|planned| planned.to == dir.display().to_string()));
    let mut after = plan.trash_after.clone();
    after.sort();
    assert_eq!(
        after,
        vec![
            dir.join("A").display().to_string(),
            dir.join("B").display().to_string()
        ]
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a_package_is_one_item_and_never_taken_apart() {
    let root = scratch();
    let dir = root.path();
    write(&dir.join("Apps/Tool.app/Contents/Info.plist"), "plist");
    write(&dir.join("Top.app/Contents/Info.plist"), "plist");
    write(&dir.join("Apps/readme.txt"), "read");

    let flat = flatten_plan(dir).unwrap();
    let mut names: Vec<_> = flat.moves.iter().map(|planned| &planned.name).collect();
    names.sort();
    assert_eq!(names, ["Tool.app", "readme.txt"]);
    assert_eq!(flat.trash_after, [dir.join("Apps").display().to_string()]);

    let into = dir.join("Into");
    std::fs::create_dir_all(&into).unwrap();
    let merged = merge_plan(&dir.join("Apps"), &into, MergePolicy::Skip).unwrap();
    assert_eq!(merged.moves.len(), 2);
    assert!(merged
        .moves
        .iter()
        .any(|planned| planned.name == "Tool.app"));
}

#[test]
fn a_file_never_replaces_a_folder_and_hidden_items_are_named() {
    let root = scratch();
    let (from, into) = (root.path().join("from"), root.path().join("into"));
    write(&into.join("data/kept.txt"), "kept");
    write(&into.join("Tool.app/old"), "old");
    write(&from.join("data"), "a file");
    write(&from.join("Tool.app/new"), "new");
    write(&from.join(".env"), "hidden");
    write(&from.join(".DS_Store"), "junk");
    for policy in [MergePolicy::KeepNewer, MergePolicy::Replace] {
        let plan = merge_plan(&from, &into, policy).unwrap();
        let data = plan.moves.iter().find(|one| one.from.ends_with("data"));
        let data = data.unwrap();
        assert_eq!((data.name.as_str(), data.replace), ("data 2", false));
        assert_eq!(plan.skipped, vec![from.join(".env").display().to_string()]);
    }
    let newer = merge_plan(&from, &into, MergePolicy::KeepNewer).unwrap();
    assert!(newer
        .moves
        .iter()
        .any(|one| one.name == "Tool 2.app" && !one.replace));
}

#[test]
fn merging_follows_its_policy_for_names_already_there() {
    let root = scratch();
    let from = root.path().join("from");
    let into = root.path().join("into");
    write(&from.join("same.txt"), "from");
    write(&from.join("new.txt"), "new");
    write(&from.join("sub/inner.txt"), "inner");
    write(&into.join("same.txt"), "into");
    write(&into.join("same 2.txt"), "taken");

    let skip = merge_plan(&from, &into, MergePolicy::Skip).unwrap();
    assert_eq!(
        skip.skipped,
        vec![from.join("same.txt").display().to_string()]
    );
    assert_eq!(skip.moves.len(), 2);
    assert_eq!(skip.trash_after, vec![from.display().to_string()]);
    let inner = skip
        .moves
        .iter()
        .find(|planned| planned.name == "inner.txt")
        .unwrap();
    assert_eq!(inner.to, into.join("sub").display().to_string());

    let replace = merge_plan(&from, &into, MergePolicy::Replace).unwrap();
    assert!(replace
        .moves
        .iter()
        .any(|planned| planned.name == "same.txt" && planned.replace));

    let both = merge_plan(&from, &into, MergePolicy::KeepBoth).unwrap();
    assert!(both
        .moves
        .iter()
        .any(|planned| planned.name == "same 3.txt" && !planned.replace));

    set_modified(&from.join("same.txt"), 1_000_000);
    set_modified(&into.join("same.txt"), 2_000_000);
    let older = merge_plan(&from, &into, MergePolicy::KeepNewer).unwrap();
    assert_eq!(older.skipped.len(), 1);
    set_modified(&from.join("same.txt"), 3_000_000);
    let newer = merge_plan(&from, &into, MergePolicy::KeepNewer).unwrap();
    assert!(newer.skipped.is_empty());
    assert!(newer
        .moves
        .iter()
        .any(|planned| planned.name == "same.txt" && planned.replace));
}

#[test]
fn a_folder_never_merges_into_itself() {
    let root = scratch();
    let outer = root.path().join("outer");
    let inner = outer.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    assert!(merge_plan(&outer, &inner, MergePolicy::Skip).is_err());
    assert!(merge_plan(&inner, &outer, MergePolicy::Skip).is_err());
}

#[test]
fn steps_rename_on_one_drive_and_make_missing_folders() {
    let root = scratch();
    let file = root.path().join("a.txt");
    write(&file, "a");
    std::fs::create_dir_all(root.path().join("New")).unwrap();
    let plan = Plan {
        moves: vec![Move {
            from: file.display().to_string(),
            to: root.path().join("New/Deeper").display().to_string(),
            name: "a.txt".into(),
            replace: false,
        }],
        ..Plan::default()
    };
    let steps = steps_of(&plan).unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].size, 0);
    assert!(steps[0].dir.is_some());

    ensure_dir(&root.path().join("New/Deeper")).unwrap();
    assert!(root.path().join("New/Deeper").is_dir());
    ensure_dir(&root.path().join("New/Deeper")).unwrap();
}

#[test]
fn a_folder_of_empty_folders_holds_no_files() {
    let root = scratch();
    let dir = root.path().join("tree");
    std::fs::create_dir_all(dir.join("a/b")).unwrap();
    assert!(holds_no_files(&dir));
    write(&dir.join("a/b/file.txt"), "x");
    assert!(!holds_no_files(&dir));
    assert!(!holds_no_files(&root.path().join("missing")));
    write(&root.path().join("left/.DS_Store"), "finder");
    assert!(holds_no_files(&root.path().join("left")));
}

#[cfg(unix)]
#[test]
fn changed_attributes_are_undone_and_redone() {
    use std::os::unix::fs::PermissionsExt;
    let root = scratch();
    let file = root.path().join("script.sh");
    write(&file, "echo");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let window = "arrange-attributes";

    let entry = set_attributes(window, &file, Some(0o755), Some(1_600_000_000_000), None).unwrap();
    assert_eq!(entry.name, "script.sh");
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&file), 0o755);
    assert_eq!(
        undo::state_of(window).undo.as_deref(),
        Some("Undo Change Attributes")
    );

    undo::step(window, true).unwrap();
    assert_eq!(mode(&file), 0o644);
    undo::step(window, false).unwrap();
    assert_eq!(mode(&file), 0o755);
    let kept = kept_now(&file).unwrap();
    assert_eq!(
        kept.modified,
        Some(UNIX_EPOCH + Duration::from_millis(1_600_000_000_000))
    );
}

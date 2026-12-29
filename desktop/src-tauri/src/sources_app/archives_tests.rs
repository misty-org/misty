use std::io::Read;
use std::path::Path;

use misty_core::jobs::{Jobs, Kinds, Outcome};

use super::*;
use crate::files::entry::FinderTag;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-archives-")
        .tempdir()
        .unwrap()
}

fn write(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, body).unwrap();
}

fn zip_entries(path: &Path) -> Vec<(String, String)> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let mut body = String::new();
        entry.read_to_string(&mut body).unwrap();
        entries.push((entry.name().to_owned(), body));
    }
    entries.sort();
    entries
}

async fn export(from: &Path, to: &Path) -> TransferResult {
    let mut kinds = Kinds::new();
    crate::files::jobs::register(&mut kinds);
    let jobs = Jobs::in_memory(kinds, tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    let job = ExportJob {
        from: ExportFrom::Disk {
            path: from.display().to_string(),
        },
        to: to.display().to_string(),
        name: crate::files::display_name(from),
    };
    assert_eq!(
        misty_core::jobs::Job::label(&job),
        format!(
            "Exporting \u{201c}{}\u{201d}",
            crate::files::display_name(from)
        )
    );
    let id = jobs.dispatch(job).unwrap();
    match jobs.wait(id).await {
        Outcome::Completed(value) => serde_json::from_value(value).unwrap(),
        other => panic!("the export ended {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_export_holds_every_file_and_a_manifest_of_tags_and_times() {
    let root = scratch();
    let folder = root.path().join("Trip");
    write(&folder.join("notes.md"), "plan");
    write(&folder.join("day1/beach.txt"), "sand");
    write(&folder.join(".misty-held/skip.txt"), "skip");
    files_write_tags(
        &folder.join("notes.md"),
        &[FinderTag {
            name: "Red".into(),
            color: 6,
        }],
    )
    .unwrap();
    let out = root.path().join("Out");
    std::fs::create_dir_all(&out).unwrap();

    let result = export(&folder, &out).await;

    assert!(result.failed.is_empty(), "{:?}", result.failed);
    let zip = out.join("Trip.zip");
    assert_eq!(result.created, vec![zip.display().to_string()]);
    let entries = zip_entries(&zip);
    let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        vec!["Trip/day1/beach.txt", "Trip/notes.md", MANIFEST]
    );
    assert_eq!(entries[0].1, "sand");
    let manifest: Value = serde_json::from_str(&entries[2].1).unwrap();
    assert_eq!(manifest["name"], "Trip");
    assert_eq!(manifest["madeBy"], "Misty");
    let notes = manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["path"] == "Trip/notes.md")
        .unwrap();
    assert_eq!(notes["tags"], json!(["Red"]));
    assert!(notes["modified"].as_i64().unwrap() > 0);

    let again = export(&folder, &out).await;
    assert_eq!(
        again.created,
        vec![out.join("Trip 2.zip").display().to_string()],
        "a second export never replaces the first"
    );
}

#[test]
fn restoring_a_manifest_puts_back_times_and_tags_and_removes_it() {
    let root = scratch();
    let folder = root.path();
    write(&folder.join("Trip/notes.md"), "plan");
    write(&folder.join("Trip/plain.txt"), "plain");
    let modified = 1_700_000_000_000i64;
    let manifest = json!({
        "format": 1,
        "files": [
            { "path": "Trip/notes.md", "modified": modified, "tags": ["Blue", "Work"] },
            { "path": "Trip/plain.txt", "modified": 0, "tags": [] },
            { "path": "../outside.txt", "modified": modified, "tags": ["Red"] },
            { "path": "Trip/missing.txt", "modified": modified, "tags": ["Red"] },
            { "modified": modified },
        ],
    });
    write(&folder.join(MANIFEST), &manifest.to_string());

    restore_manifest(folder);

    assert!(!folder.join(MANIFEST).exists());
    let meta = std::fs::metadata(folder.join("Trip/notes.md")).unwrap();
    let at = meta
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    assert_eq!(at, modified);
    let tags = files_read_tags(&folder.join("Trip/notes.md"));
    assert_eq!(
        tags,
        vec![
            FinderTag {
                name: "Blue".into(),
                color: 4
            },
            FinderTag {
                name: "Work".into(),
                color: 0
            },
        ]
    );
    assert!(files_read_tags(&folder.join("Trip/plain.txt")).is_empty());
    assert!(!folder.join("Trip/missing.txt").exists());
    assert!(!root.path().join("../outside.txt").exists());
}

#[test]
fn a_folder_without_a_readable_manifest_is_left_alone() {
    let root = scratch();
    restore_manifest(root.path());
    for theirs in ["not json", "{\"files\": 3}", "{\"files\": []}"] {
        write(&root.path().join(MANIFEST), theirs);
        restore_manifest(root.path());
        assert!(root.path().join(MANIFEST).exists(), "{theirs}");
    }
}

#[test]
fn finder_colors_follow_finder_s_numbers() {
    let colors: Vec<u8> = [
        "Gray", "Green", "Purple", "Blue", "Yellow", "Red", "Orange", "Work",
    ]
    .iter()
    .map(|name| finder_color(name))
    .collect();
    assert_eq!(colors, vec![1, 2, 3, 4, 5, 6, 7, 0]);
}

#[test]
fn a_backup_gathers_databases_but_skips_caches() {
    let root = scratch();
    let dir = root.path();
    for path in [
        "sources.db",
        "src_1/source.db",
        "cache/thumbs.db",
        "content/index.db",
        "src_1/notes.txt",
    ] {
        write(&dir.join(path), "x");
    }

    let mut names: Vec<String> = databases_under(dir, "sources/")
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    names.sort();

    assert_eq!(
        names,
        vec!["sources/sources.db", "sources/src_1/source.db",]
    );
    assert!(databases_under(&dir.join("missing"), "x/").is_empty());
}

#[test]
fn a_database_is_copied_whole_with_its_rows() {
    let root = scratch();
    let from = root.path().join("albums.db");
    let db = rusqlite::Connection::open(&from).unwrap();
    db.execute_batch(
        "PRAGMA journal_mode = WAL; CREATE TABLE album (name TEXT);
         INSERT INTO album VALUES ('Summer'), ('Winter');",
    )
    .unwrap();
    let to = root.path().join("copy.db");

    copy_database(&from, &to).unwrap();
    drop(db);

    let copy = rusqlite::Connection::open(&to).unwrap();
    let count: i64 = copy
        .query_row("SELECT COUNT(*) FROM album", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 2);
    assert!(
        copy_database(&from, &to).is_err(),
        "VACUUM INTO never overwrites"
    );
}

fn backup_zip(path: &Path, manifest: Option<Value>, files: &[(&str, &str)]) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    for (name, body) in files {
        zip.start_file(*name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    if let Some(manifest) = manifest {
        zip.start_file(BACKUP_MANIFEST, options).unwrap();
        zip.write_all(manifest.to_string().as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn only_a_misty_backup_of_this_format_is_staged() {
    let root = scratch();
    let pending = root.path().join("home").join(PENDING);

    let stranger = root.path().join("other.zip");
    backup_zip(&stranger, None, &[("a.txt", "a")]);
    assert_eq!(
        stage_restore(&stranger, &pending).unwrap_err(),
        "That isn't a Misty backup."
    );

    let newer = root.path().join("newer.zip");
    backup_zip(&newer, Some(json!({ "format": 99 })), &[]);
    assert_eq!(
        stage_restore(&newer, &pending).unwrap_err(),
        "That backup was made by a different Misty."
    );

    let good = root.path().join("misty-backup.zip");
    backup_zip(
        &good,
        Some(json!({ "format": BACKUP_FORMAT })),
        &[
            ("sources/sources.db", "db"),
            ("settings.json", "[]"),
            ("../escape.txt", "no"),
        ],
    );
    stage_restore(&good, &pending).unwrap();
    assert_eq!(
        std::fs::read_to_string(pending.join("sources/sources.db")).unwrap(),
        "db"
    );
    assert!(pending.join(BACKUP_MANIFEST).exists());
    assert!(!pending.parent().unwrap().join("escape.txt").exists());
}

fn settings(dir: &Path) -> misty_core::storage::store::Store {
    misty_core::storage::store::Store::at(dir.join("misty.db"))
}

#[test]
fn a_backup_comes_back_whole_and_lets_no_one_do_anything() {
    let root = scratch();
    let home = root.path();
    let store = settings(home);
    for (scope, value) in [
        ("files:cloud-clients", json!({ "gdriveClientId": "g" })),
        ("grant:disk", json!({ "on": true })),
        ("permission:agent-delete", json!({ "on": true })),
        ("files:opened-folders", json!(["/"])),
    ] {
        save_setting(&store, scope, &value).unwrap();
    }
    let places = home.join("sources");
    std::fs::create_dir_all(places.join("src_1")).unwrap();
    for name in ["sources.db", "src_1/source.db"] {
        let db = rusqlite::Connection::open(places.join(name)).unwrap();
        db.execute_batch(
            "CREATE TABLE source (id TEXT, origin TEXT);
             INSERT INTO source VALUES ('src_1', 'here'), ('src_2', 'a server');",
        )
        .unwrap();
    }
    write(&places.join("known_hosts"), "then");
    let versions = home.join("versions");
    write(&versions.join("blobs/ab/abcd"), "an older version");
    let kept = Kept {
        sources: places.clone(),
        versions: Some(versions.clone()),
        settings: store.clone(),
    };
    let out = home.join("Backups");
    std::fs::create_dir_all(&out).unwrap();
    let backup = kept.back_up(&out).unwrap();
    let names: Vec<String> = {
        let zip = zip::ZipArchive::new(std::fs::File::open(&backup).unwrap()).unwrap();
        zip.file_names().map(str::to_owned).collect()
    };
    assert!(!names.iter().any(|name| name.contains("known_hosts")));
    assert_eq!(
        std::fs::read_dir(&out).unwrap().count(),
        1,
        "nothing half made"
    );
    assert_eq!(
        std::fs::read_dir(&places).unwrap().count(),
        3,
        "no copies left behind"
    );

    let pending = home.join(PENDING);
    stage_restore(&backup, &pending).unwrap();
    // As it might be when it is put back: another place added, and settings changed.
    write(&places.join("src_new/source.db"), "x");
    rusqlite::Connection::open(places.join("sources.db"))
        .unwrap()
        .execute_batch(
            "UPDATE source SET origin = 'another server' WHERE id = 'src_2';
             INSERT INTO source VALUES ('src_new', 'new');",
        )
        .unwrap();
    write(&places.join("known_hosts"), "now");
    write(&versions.join("blobs/ab/abcd"), "changed");
    let store = settings(root.path().join("later").as_path());
    save_setting(&store, "grant:disk", &json!({ "on": false })).unwrap();
    let mut saved = zip_settings(&pending);
    saved["grant:disk"] = json!({ "on": true });
    write(&pending.join(BACKUP_SETTINGS), &saved.to_string());

    let forgotten = std::cell::RefCell::new(Vec::new());
    let given = std::cell::RefCell::new(Vec::new());
    let sign_ins = SignIns {
        take: &|id| {
            forgotten.borrow_mut().push(id.to_owned());
            Ok(Some(format!("sign-in of {id}")))
        },
        give: &|id, secret| {
            given.borrow_mut().push((id.to_owned(), secret.to_owned()));
            Ok(())
        },
    };
    // A restore that can't happen costs no sign-in.
    let in_the_way = places.with_extension("before-restore");
    write(&in_the_way, "a file where the old places would step aside");
    assert!(put_back(&pending, &places, &versions, &store, &sign_ins).is_err());
    std::fs::remove_file(&in_the_way).unwrap();
    assert_eq!(given.borrow().len(), 2);
    forgotten.borrow_mut().clear();
    given.borrow_mut().clear();

    put_back(&pending, &places, &versions, &store, &sign_ins).unwrap();

    assert_eq!(*forgotten.borrow(), vec!["src_2", "src_new"]);
    assert!(given.borrow().is_empty());
    assert!(!places.join("src_new").exists());
    let db = rusqlite::Connection::open(places.join("src_1/source.db")).unwrap();
    let name: String = db
        .query_row("SELECT origin FROM source WHERE id = 'src_1'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(name, "here");
    assert_eq!(
        std::fs::read_to_string(places.join("known_hosts")).unwrap(),
        "now"
    );
    assert_eq!(
        std::fs::read_to_string(versions.join("blobs/ab/abcd")).unwrap(),
        "an older version"
    );
    let clients: Option<Value> = setting(&store, "files:cloud-clients");
    assert_eq!(clients.unwrap()["gdriveClientId"], "g");
    let disk: Option<Value> = setting(&store, "grant:disk");
    assert_eq!(disk.unwrap()["on"], false, "a backup can't let anyone in");
    assert!(setting::<Value>(&store, "permission:agent-delete").is_none());
    assert!(setting::<Value>(&store, "files:opened-folders").is_none());
}

fn zip_settings(pending: &Path) -> Value {
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(pending.join(BACKUP_SETTINGS)).unwrap())
            .unwrap();
    assert_eq!(
        saved.as_object().unwrap().keys().collect::<Vec<_>>(),
        vec!["files:cloud-clients"]
    );
    saved
}

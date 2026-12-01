use std::io::Read;
use std::path::Path;

use jobs::{Jobs, Kinds, Outcome};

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
        jobs::Job::label(&job),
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
    crate::files::tags::write_tags(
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
    let tags = crate::files::tags::read_tags(&folder.join("Trip/notes.md"));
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
    assert!(crate::files::tags::read_tags(&folder.join("Trip/plain.txt")).is_empty());
    assert!(!folder.join("Trip/missing.txt").exists());
    assert!(!root.path().join("../outside.txt").exists());
}

#[test]
fn a_folder_without_a_readable_manifest_is_left_alone() {
    let root = scratch();
    restore_manifest(root.path());
    write(&root.path().join(MANIFEST), "not json");
    restore_manifest(root.path());
    assert!(root.path().join(MANIFEST).exists());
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
fn a_backup_gathers_databases_but_skips_caches_and_staging() {
    let root = scratch();
    let dir = root.path();
    for path in [
        "sources.db",
        "src_1/source.db",
        "src_1/meaning.db",
        "cache/thumbs.db",
        "content/index.db",
        "meaning-staging/a.db",
        "src_1/notes.txt",
    ] {
        write(&dir.join(path), "x");
    }

    let mut found = Vec::new();
    databases_under(dir, "sources/", &mut found);
    let mut names: Vec<String> = found.into_iter().map(|(name, _)| name).collect();
    names.sort();

    assert_eq!(
        names,
        vec![
            "sources/sources.db",
            "sources/src_1/meaning.db",
            "sources/src_1/source.db",
        ]
    );
    let mut none = Vec::new();
    databases_under(&dir.join("missing"), "x/", &mut none);
    assert!(none.is_empty());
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
    let _serial = staging();
    let root = scratch();
    let pending = pending_dir().unwrap();

    let stranger = root.path().join("other.zip");
    backup_zip(&stranger, None, &[("a.txt", "a")]);
    assert_eq!(
        stage_restore(&stranger).unwrap_err(),
        "That isn't a Misty backup."
    );

    let newer = root.path().join("newer.zip");
    backup_zip(&newer, Some(json!({ "format": 99 })), &[]);
    assert_eq!(
        stage_restore(&newer).unwrap_err(),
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
    stage_restore(&good).unwrap();
    assert_eq!(
        std::fs::read_to_string(pending.join("sources/sources.db")).unwrap(),
        "db"
    );
    assert!(pending.join(BACKUP_MANIFEST).exists());
    assert!(!pending.parent().unwrap().join("escape.txt").exists());
    let _ = std::fs::remove_dir_all(&pending);
}

static STAGING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn staging() -> std::sync::MutexGuard<'static, ()> {
    STAGING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

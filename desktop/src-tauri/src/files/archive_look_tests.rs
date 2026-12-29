use std::io::Write;

use zip::{write::SimpleFileOptions, ZipWriter};

use super::*;

struct Scratch {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn scratch() -> Scratch {
    let dir = tempfile::Builder::new()
        .prefix("misty-look-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    Scratch { _dir: dir, root }
}

fn zip_of(path: &Path, entries: &[(&str, &[u8])]) {
    let mut writer = ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = SimpleFileOptions::default();
    for (name, body) in entries {
        if name.ends_with('/') {
            writer.add_directory(*name, options).unwrap();
        } else {
            writer.start_file(*name, options).unwrap();
            writer.write_all(body).unwrap();
        }
    }
    writer.finish().unwrap();
}

/// A tar whose names are written as they are, since the builder refuses ones that lead out.
fn tar_bytes(entries: &[(&str, tar::EntryType, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, kind, body) in entries {
        let mut header = tar::Header::new_gnu();
        header.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_entry_type(*kind);
        header.set_size(body.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(1_700_000_000);
        header.set_cksum();
        builder.append(&header, *body).unwrap();
    }
    builder.into_inner().unwrap()
}

fn gzipped(bytes: &[u8]) -> Vec<u8> {
    let mut writer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    writer.write_all(bytes).unwrap();
    writer.finish().unwrap()
}

fn seen(archive: &Path) -> ArchiveLook {
    look(archive, &Stop::default()).unwrap()
}

fn paths(look: &ArchiveLook) -> Vec<&str> {
    look.items.iter().map(|item| item.path.as_str()).collect()
}

use tar::EntryType as Kind;

#[test]
fn a_zip_lists_what_it_holds_and_leaves_out_what_would_land_outside() {
    let root = scratch();
    let archive = root.root.join("trip.zip");
    zip_of(
        &archive,
        &[
            ("trip/", b""),
            ("trip/day.txt", b"sand"),
            ("__MACOSX/trip/._day.txt", b"fork"),
            ("../../escape.txt", b"no"),
            ("/etc/passwd", b"no"),
            ("trip/../../up.txt", b"no"),
        ],
    );
    let found = seen(&archive);
    assert_eq!(paths(&found), vec!["trip", "trip/day.txt"]);
    assert_eq!(found.items[0].kind, FileKind::Folder);
    assert_eq!(found.items[1].size, 4);
    assert!(found.items[1].modified_ms.is_some());
    assert_eq!((found.left_out, found.cut), (3, false));
    assert_eq!(std::fs::read_dir(&root.root).unwrap().count(), 1);
}

#[test]
fn a_tar_lists_links_and_dates_and_leaves_out_the_rest() {
    let root = scratch();
    let bytes = tar_bytes(&[
        ("app/readme.txt", Kind::Regular, b"read me"),
        ("app/link", Kind::Symlink, b""),
        ("../out.txt", Kind::Regular, b"no"),
        ("/abs.txt", Kind::Regular, b"no"),
        ("app/pipe", Kind::Fifo, b""),
        ("app/readme.txt", Kind::Regular, b"twice"),
    ]);
    for (name, bytes) in [("app.tar", bytes.clone()), ("app.tar.gz", gzipped(&bytes))] {
        let archive = root.root.join(name);
        std::fs::write(&archive, bytes).unwrap();
        let found = seen(&archive);
        assert_eq!(paths(&found), vec!["app/readme.txt", "app/link"], "{name}");
        assert_eq!(found.items[0].size, 7);
        assert_eq!(found.items[0].modified_ms, Some(1_700_000_000_000));
        assert_eq!(found.items[1].kind, FileKind::Link);
        assert_eq!(found.left_out, 4);
    }
}

#[test]
fn a_file_inside_is_read_without_unpacking() {
    let root = scratch();
    let zip = root.root.join("a.zip");
    zip_of(
        &zip,
        &[("a/one.txt", b"first words"), ("a/two.bin", b"\0\x01")],
    );
    let tar = root.root.join("a.tgz");
    let bytes = tar_bytes(&[
        ("a/one.txt", Kind::Regular, b"first words"),
        ("a/two.bin", Kind::Regular, b"\0\x01"),
        ("a/link", Kind::Symlink, b""),
    ]);
    std::fs::write(&tar, gzipped(&bytes)).unwrap();
    for archive in [&zip, &tar] {
        let start = head(archive, "a/one.txt", 5).unwrap();
        assert_eq!(
            (start.text.as_str(), start.truncated, start.binary),
            ("first", true, false)
        );
        assert!(head(archive, "a/two.bin", 100).unwrap().binary);
        assert!(head(archive, "a/none.txt", 5).is_err());
        assert!(head(archive, "../a/one.txt", 5).is_err());
        assert_eq!(*file(archive, "a/one.txt").unwrap(), b"first words");
    }
    assert!(head(&tar, "a/link", 5).is_err());
    assert_eq!(std::fs::read_dir(&root.root).unwrap().count(), 2);
}

#[test]
fn a_replaced_archive_is_read_again() {
    let root = scratch();
    let archive = root.root.join("a.zip");
    zip_of(&archive, &[("a.txt", b"old")]);
    assert_eq!(*file(&archive, "a.txt").unwrap(), b"old");
    zip_of(&archive, &[("a.txt", b"newer words")]);
    assert_eq!(*file(&archive, "a.txt").unwrap(), b"newer words");
}

#[test]
fn a_locked_item_is_listed_as_locked_and_not_opened() {
    let root = scratch();
    let archive = root.root.join("secret.zip");
    zip_of(&archive, &[("secret.txt", b"words")]);
    let mut bytes = std::fs::read(&archive).unwrap();
    for (mark, flags) in [(b"PK\x03\x04", 6), (b"PK\x01\x02", 8)] {
        let at = bytes.windows(4).position(|four| four == mark).unwrap();
        bytes[at + flags] |= 1;
    }
    std::fs::write(&archive, bytes).unwrap();
    assert!(seen(&archive).items[0].locked);
    assert!(head(&archive, "secret.txt", 10).is_err());
}

#[test]
fn a_huge_or_deep_list_has_an_end() {
    let root = scratch();
    let archive = root.root.join("many.zip");
    let mut writer = ZipWriter::new(std::fs::File::create(&archive).unwrap());
    let options = SimpleFileOptions::default();
    for index in 0..LISTED_MOST + 5 {
        writer.start_file(format!("{index}"), options).unwrap();
    }
    writer.finish().unwrap();
    let found = seen(&archive);
    assert_eq!((found.items.len(), found.cut), (LISTED_MOST, true));

    let deep = root.root.join("deep.zip");
    let name = format!("{}end.txt", "d/".repeat(DEEPEST));
    zip_of(&deep, &[(name.as_str(), b"x"), ("near.txt", b"x")]);
    let found = seen(&deep);
    assert_eq!((paths(&found), found.left_out), (vec!["near.txt"], 1));
}

#[test]
fn a_damaged_archive_says_so_or_shows_what_could_be_read() {
    let root = scratch();
    for name in ["junk.zip", "junk.tar", "junk.tar.gz", "junk.txt"] {
        let junk = root.root.join(name);
        std::fs::write(&junk, "this is not an archive").unwrap();
        assert!(look(&junk, &Stop::default()).is_err(), "{name}");
        assert!(head(&junk, "a.txt", 10).is_err(), "{name}");
    }
    let whole = tar_bytes(&[
        ("one.txt", Kind::Regular, b"one"),
        ("two.txt", Kind::Regular, &[7; 5000]),
    ]);
    let cut = root.root.join("cut.tar");
    std::fs::write(&cut, &whole[..512 * 3 + 100]).unwrap();
    let found = seen(&cut);
    assert_eq!(
        (paths(&found), found.cut),
        (vec!["one.txt", "two.txt"], true)
    );

    let zip = root.root.join("whole.zip");
    zip_of(&zip, &[("a.txt", b"a"), ("b.txt", b"b")]);
    let bytes = std::fs::read(&zip).unwrap();
    for end in 0..bytes.len() {
        std::fs::write(&zip, &bytes[..end]).unwrap();
        let _ = look(&zip, &Stop::default());
    }
    for at in 0..bytes.len() {
        let mut spoiled = bytes.clone();
        spoiled[at] ^= 0xff;
        std::fs::write(&zip, spoiled).unwrap();
        let _ = look(&zip, &Stop::default());
        let _ = head(&zip, "a.txt", 10);
    }
}

#[test]
fn looking_can_be_stopped() {
    let root = scratch();
    let archive = root.root.join("a.zip");
    zip_of(&archive, &[("a.txt", b"a")]);
    let stop = Stop::default();
    stop.stop();
    assert!(look(&archive, &stop).is_err());
}

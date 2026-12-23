use std::path::Path;

use super::*;
use std::io::Write;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

struct Scratch {
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
}

impl Scratch {
    fn path(&self) -> &Path {
        &self.root
    }
}

fn scratch() -> Scratch {
    let dir = tempfile::Builder::new()
        .prefix("misty-archive-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    Scratch { _dir: dir, root }
}

fn put(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, body).unwrap();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// Just the folder, for the tests that look at what is in it.
fn extract(window: &str, archive: &Path, op: &mut Op) -> Result<std::path::PathBuf, String> {
    super::extract(window, archive, op).map(|(folder, _)| folder)
}

fn op() -> Op {
    Op::detached("archive-tests", "op")
}

fn names_in(zip: &Path) -> Vec<String> {
    let archive = ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
    let mut names: Vec<String> = archive.file_names().map(str::to_owned).collect();
    names.sort();
    names
}

fn tar_of(path: &Path, gzipped: bool, entries: &[(&str, &[u8])]) {
    let file = std::fs::File::create(path).unwrap();
    let writer: Box<dyn Write> = if gzipped {
        Box::new(flate2::write::GzEncoder::new(
            file,
            flate2::Compression::fast(),
        ))
    } else {
        Box::new(file)
    };
    let mut builder = tar::Builder::new(writer);
    for (name, body) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(if name.ends_with(".sh") { 0o755 } else { 0o644 });
        header.set_cksum();
        builder.append_data(&mut header, name, *body).unwrap();
    }
    builder.into_inner().unwrap().flush().unwrap();
}

#[test]
fn compressing_one_item_names_the_zip_after_it_and_extracting_brings_it_back() {
    let root = scratch();
    let folder = root.path().join("Trip");
    put(&folder.join("day1/beach.txt"), "sand");
    put(&folder.join("notes.md"), "plan");
    put(&folder.join(".DS_Store"), "finder");

    let zip = compress("archive-tests", std::slice::from_ref(&folder), &mut op()).unwrap();

    assert_eq!(zip, root.path().join("Trip.zip"));
    assert_eq!(
        names_in(&zip),
        vec![
            "Trip/",
            "Trip/day1/",
            "Trip/day1/beach.txt",
            "Trip/notes.md"
        ]
    );

    let out = root.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let moved = out.join("Trip.zip");
    std::fs::rename(&zip, &moved).unwrap();
    let landed = extract("archive-tests", &moved, &mut op()).unwrap();
    assert_eq!(landed, out.join("Trip"));
    assert_eq!(read(&out.join("Trip/Trip/day1/beach.txt")), "sand");
    assert_eq!(read(&out.join("Trip/Trip/notes.md")), "plan");

    let again = extract("archive-tests", &moved, &mut op()).unwrap();
    assert_eq!(again, out.join("Trip 2"), "extracting again never merges");
}

#[test]
fn several_items_make_an_archive_that_never_replaces_another() {
    let root = scratch();
    let (a, b) = (root.path().join("a.txt"), root.path().join("b.txt"));
    put(&a, "a");
    put(&b, "b");

    let first = compress("archive-tests", &[a.clone(), b.clone()], &mut op()).unwrap();
    let second = compress("archive-tests", &[a, b], &mut op()).unwrap();

    assert_eq!(first, root.path().join("Archive.zip"));
    assert_eq!(second, root.path().join("Archive 2.zip"));
    assert_eq!(names_in(&first), vec!["a.txt", "b.txt"]);
    assert!(compress("archive-tests", &[], &mut op()).is_err());
}

#[test]
fn tar_and_gzipped_tar_open_into_a_folder_of_their_name() {
    let root = scratch();
    let plain = root.path().join("src.tar");
    tar_of(
        &plain,
        false,
        &[("src/a.txt", b"a"), ("src/run.sh", b"echo")],
    );
    let gzipped = root.path().join("logs.tgz");
    tar_of(&gzipped, true, &[("today.log", b"ok")]);

    let opened = extract("archive-tests", &plain, &mut op()).unwrap();
    assert_eq!(opened, root.path().join("src"));
    assert_eq!(read(&opened.join("src/a.txt")), "a");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(opened.join("src/run.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111, "a script stays runnable");
    }
    let logs = extract("archive-tests", &gzipped, &mut op()).unwrap();
    assert_eq!(read(&logs.join("today.log")), "ok");
}

#[test]
fn a_broken_archive_leaves_nothing_behind() {
    let root = scratch();
    let broken = root.path().join("broken.zip");
    put(&broken, "this is not a zip");
    assert!(extract("archive-tests", &broken, &mut op()).is_err());
    assert!(!root.path().join("broken").exists());

    let notes = root.path().join("notes.txt");
    put(&notes, "x");
    let error = extract("archive-tests", &notes, &mut op()).unwrap_err();
    assert!(error.contains("isn't an archive"), "{error}");
}

#[test]
fn an_archive_with_no_name_opens_as_archive() {
    let root = scratch();
    let nameless = root.path().join(".zip");
    let file = std::fs::File::create(&nameless).unwrap();
    let mut writer = ZipWriter::new(file);
    writer
        .start_file("inside.txt", SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"in").unwrap();
    writer.finish().unwrap();

    let landed = extract("archive-tests", &nameless, &mut op()).unwrap();
    assert_eq!(landed, root.path().join("Archive"));
    assert_eq!(read(&landed.join("inside.txt")), "in");
}

#[test]
fn macos_resource_forks_and_links_in_a_zip_are_skipped() {
    let root = scratch();
    let archive = root.path().join("mac.zip");
    let file = std::fs::File::create(&archive).unwrap();
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    writer.start_file("__MACOSX/._a.txt", options).unwrap();
    writer.write_all(b"fork").unwrap();
    writer.add_directory("folder/", options).unwrap();
    writer.start_file("folder/a.txt", options).unwrap();
    writer.write_all(b"a").unwrap();
    writer
        .add_symlink("folder/link", "/etc/hosts", options)
        .unwrap();
    writer.finish().unwrap();

    let landed = extract("archive-tests", &archive, &mut op()).unwrap();
    assert_eq!(read(&landed.join("folder/a.txt")), "a");
    assert!(!landed.join("__MACOSX").exists());
    assert!(std::fs::symlink_metadata(landed.join("folder/link")).is_err());
}

#[cfg(unix)]
#[test]
fn the_system_tar_opens_other_tars_and_links_leading_out_are_taken_away() {
    if installed(&["tar"]).is_none() {
        return;
    }
    let root = scratch();
    let source = root.path().join("source");
    put(&source.join("pkg/readme.txt"), "read me");
    std::os::unix::fs::symlink("readme.txt", source.join("pkg/inside")).unwrap();
    std::os::unix::fs::symlink("../../../../etc/hosts", source.join("pkg/outside")).unwrap();
    let archive = root.path().join("pkg.tar.bz2");
    let made = Command::new("tar")
        .arg("-cjf")
        .arg(&archive)
        .arg("-C")
        .arg(&source)
        .arg("pkg")
        .status()
        .unwrap();
    assert!(made.success());

    let landed = extract("archive-tests", &archive, &mut op()).unwrap();

    assert_eq!(landed, root.path().join("pkg"));
    assert_eq!(read(&landed.join("pkg/readme.txt")), "read me");
    assert!(std::fs::symlink_metadata(landed.join("pkg/inside")).is_ok());
    assert!(std::fs::symlink_metadata(landed.join("pkg/outside")).is_err());
    let hidden: Vec<_> = std::fs::read_dir(root.path())
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(".misty-"))
        .collect();
    assert!(hidden.is_empty(), "the tool's own folder is gone");

    let broken = root.path().join("broken.tar.xz");
    put(&broken, "not an archive");
    assert!(extract("archive-tests", &broken, &mut op()).is_err());
    assert!(!root.path().join("broken").exists());
}

fn left_over(folder: &Path) -> Vec<String> {
    std::fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".misty-"))
        .collect()
}

#[cfg(unix)]
#[test]
fn a_zip_that_would_miss_something_is_not_made() {
    use std::os::unix::fs::PermissionsExt;
    let root = scratch();
    let folder = root.path().join("Trip");
    put(&folder.join("a.txt"), "a");
    put(&folder.join(".env"), "KEY=1");
    put(&folder.join("shut/b.txt"), "b");
    let shut = folder.join("shut");
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
    let error = compress("archive-tests", std::slice::from_ref(&folder), &mut op());
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(error.is_err());
    assert!(!root.path().join("Trip.zip").exists());
    assert!(left_over(root.path()).is_empty());

    let zip = compress("archive-tests", &[folder], &mut op()).unwrap();
    assert!(names_in(&zip).contains(&"Trip/.env".to_owned()));
}

#[test]
fn stopping_leaves_nothing_behind() {
    let root = scratch();
    let folder = root.path().join("Trip");
    put(&folder.join("a.txt"), "a");
    let zip = compress("archive-tests", std::slice::from_ref(&folder), &mut op()).unwrap();
    std::fs::rename(&zip, root.path().join("Old.zip")).unwrap();

    let mut stopped = op();
    stopped.stop().stop();
    assert!(compress("archive-tests", std::slice::from_ref(&folder), &mut stopped).is_err());
    assert!(extract("archive-tests", &root.path().join("Old.zip"), &mut stopped).is_err());
    assert!(!root.path().join("Trip.zip").exists());
    assert!(!root.path().join("Old").exists());
    assert!(left_over(root.path()).is_empty());
}

#[test]
fn a_folder_never_goes_in_a_zip_inside_itself() {
    let root = scratch();
    let folder = root.path().join("Trip");
    let file = folder.join("a.txt");
    put(&file, "a");
    assert!(compress("archive-tests", &[file, folder.clone()], &mut op()).is_err());
    assert!(left_over(&folder).is_empty());
}

#[cfg(unix)]
#[test]
fn links_that_stay_inside_come_out_and_the_rest_are_counted() {
    let root = scratch();
    let archive = root.path().join("app.tar");
    let mut tar = tar::Builder::new(std::fs::File::create(&archive).unwrap());
    let mut add = |kind: tar::EntryType, name: &str, points: Option<&str>, body: &[u8]| {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_size(body.len() as u64);
        header.set_mode(0o644);
        match points {
            Some(points) => tar.append_link(&mut header, name, points).unwrap(),
            None => tar.append_data(&mut header, name, body).unwrap(),
        }
    };
    use tar::EntryType as Kind;
    add(Kind::Symlink, "app/Current", Some("Versions/A"), b"");
    add(Kind::Regular, "app/Versions/A/lib.txt", None, b"library");
    add(Kind::Symlink, "app/up", Some("../notes.txt"), b"");
    add(
        Kind::Link,
        "app/same.txt",
        Some("app/Versions/A/lib.txt"),
        b"",
    );
    add(Kind::Regular, "notes.txt", None, b"notes");
    // Each of these can't come out: outside, through another link, missing, and a name taken.
    add(Kind::Symlink, "app/out", Some("../../etc"), b"");
    add(Kind::Symlink, "app/far", Some("/etc/hosts"), b"");
    add(Kind::Symlink, "app/round", Some("Current/../../.."), b"");
    add(Kind::Link, "app/gone.txt", Some("app/not-there.txt"), b"");
    add(Kind::Regular, "notes.txt", None, b"again");
    add(Kind::Fifo, "app/pipe", None, b"");
    tar.into_inner().unwrap();

    let (landed, left_out) = super::extract("archive-tests", &archive, &mut op()).unwrap();
    assert_eq!(left_out, 6);
    let app = landed.join("app");
    assert_eq!(read(&app.join("Current/lib.txt")), "library");
    assert_eq!(
        std::fs::read_link(app.join("Current")).unwrap(),
        Path::new("Versions/A")
    );
    assert_eq!(read(&app.join("up")), "notes");
    assert_eq!(read(&app.join("same.txt")), "library");
    for name in ["out", "far", "round", "gone.txt", "pipe"] {
        assert!(std::fs::symlink_metadata(app.join(name)).is_err(), "{name}");
    }

    // And what Misty zipped comes back whole, with nothing to say about it.
    let zip = compress("archive-tests", &[app], &mut op()).unwrap();
    std::fs::rename(&zip, root.path().join("again.zip")).unwrap();
    let (landed, left_out) =
        super::extract("archive-tests", &root.path().join("again.zip"), &mut op()).unwrap();
    assert_eq!(left_out, 0);
    assert_eq!(read(&landed.join("app/Current/lib.txt")), "library");
}

#[test]
fn nothing_is_written_through_a_link_in_an_archive() {
    let root = scratch();
    let archive = root.path().join("trick.zip");
    let mut writer = ZipWriter::new(std::fs::File::create(&archive).unwrap());
    let options = SimpleFileOptions::default();
    writer.add_directory("real/", options).unwrap();
    writer.add_symlink("way", "real", options).unwrap();
    writer.start_file("way/a.txt", options).unwrap();
    writer.write_all(b"a").unwrap();
    writer.finish().unwrap();
    let (landed, left_out) = super::extract("archive-tests", &archive, &mut op()).unwrap();
    assert_eq!(left_out, 1);
    assert_eq!(read(&landed.join("way/a.txt")), "a");
    assert_eq!(std::fs::read_dir(landed.join("real")).unwrap().count(), 0);
}

#[test]
fn some_of_an_archive_comes_out_with_all_the_chosen_items_hold() {
    let root = scratch();
    let folder = root.path().join("Trip");
    put(&folder.join("day1/beach.txt"), "sand");
    put(&folder.join("day1/sea/wave.txt"), "salt");
    put(&folder.join("day10/late.txt"), "late");
    put(&folder.join("notes.md"), "plan");
    let zip = compress("archive-tests", std::slice::from_ref(&folder), &mut op()).unwrap();
    let archive = root.path().join("Some.zip");
    std::fs::rename(&zip, &archive).unwrap();
    let tar = root.path().join("Tarred.tgz");
    tar_of(
        &tar,
        true,
        &[
            ("Trip/day1/beach.txt", b"sand"),
            ("Trip/day1/sea/wave.txt", b"salt"),
            ("Trip/day10/late.txt", b"late"),
            ("Trip/notes.md", b"plan"),
        ],
    );

    for archive in [&archive, &tar] {
        let chosen = ["Trip/day1".to_owned()];
        let (landed, left_out) =
            extract_some("archive-tests", archive, &chosen, &mut op()).unwrap();
        assert_eq!(left_out, 0);
        assert_eq!(read(&landed.join("Trip/day1/beach.txt")), "sand");
        assert_eq!(read(&landed.join("Trip/day1/sea/wave.txt")), "salt");
        assert!(!landed.join("Trip/day10").exists());
        assert!(!landed.join("Trip/notes.md").exists());

        let (again, _) = extract_some("archive-tests", archive, &chosen, &mut op()).unwrap();
        assert_ne!(again, landed, "it never merges into the first");
    }
}

#[test]
fn choosing_nothing_or_something_outside_extracts_nothing() {
    let root = scratch();
    let archive = root.path().join("a.tar");
    tar_of(&archive, false, &[("a.txt", b"a")]);
    for chosen in [
        vec![],
        vec!["../a.txt".to_owned()],
        vec!["/a.txt".to_owned()],
    ] {
        assert!(extract_some("archive-tests", &archive, &chosen, &mut op()).is_err());
    }
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
}

#[cfg(target_os = "macos")]
fn mark_on(path: &Path) -> Option<String> {
    let read = Command::new("/usr/bin/xattr")
        .args(["-p", "com.apple.quarantine"])
        .arg(path)
        .output()
        .unwrap();
    read.status
        .success()
        .then(|| String::from_utf8_lossy(&read.stdout).trim().to_owned())
}

/// The same few files as a zip, a gzipped tar, and one only the system's `tar` unpacks.
#[cfg(unix)]
fn one_of_each(root: &Path) -> Vec<std::path::PathBuf> {
    let source = root.join("source");
    put(&source.join("pkg/in/run.command"), "echo");
    put(&source.join("pkg/readme.txt"), "read me");
    let folder = source.join("pkg");
    let zip = compress("archive-tests", std::slice::from_ref(&folder), &mut op()).unwrap();
    let archives = ["zipped.zip", "tarred.tgz", "other.tar.bz2"].map(|name| root.join(name));
    std::fs::rename(zip, &archives[0]).unwrap();
    for (archive, how) in [(&archives[1], "-czf"), (&archives[2], "-cjf")] {
        let made = Command::new("tar")
            .arg(how)
            .arg(archive)
            .arg("-C")
            .arg(&source)
            .arg("pkg")
            .status()
            .unwrap();
        assert!(made.success());
    }
    archives.to_vec()
}

#[cfg(target_os = "macos")]
#[test]
fn what_comes_out_of_a_downloaded_archive_is_marked_as_the_archive_is() {
    const MARK: &str = "0083;60000000;Safari;00000000-0000-0000-0000-000000000000";
    let root = scratch();
    for archive in one_of_each(root.path()) {
        let plain = extract("archive-tests", &archive, &mut op()).unwrap();
        assert_eq!(mark_on(&plain.join("pkg/in/run.command")), None);

        let set = Command::new("/usr/bin/xattr")
            .args(["-w", "com.apple.quarantine", MARK])
            .arg(&archive)
            .status()
            .unwrap();
        assert!(set.success());
        let landed = extract("archive-tests", &archive, &mut op()).unwrap();
        for inside in ["", "pkg", "pkg/in", "pkg/in/run.command", "pkg/readme.txt"] {
            let made = landed.join(inside);
            assert_eq!(mark_on(&made).as_deref(), Some(MARK), "{}", made.display());
        }
    }
}

#[cfg(unix)]
#[test]
fn an_item_that_is_refused_stops_all_of_it() {
    let root = scratch();
    for archive in one_of_each(root.path()) {
        let before = std::fs::read_dir(root.path()).unwrap().count();
        let mut asked = op();
        asked.refuse_with(|path| path.ends_with("pkg/in").then(|| "pkg/in".to_owned()));
        let error = extract("archive-tests", &archive, &mut asked).unwrap_err();
        assert!(error.contains("pkg/in"), "{error}");
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), before);
        assert!(extract("archive-tests", &archive, &mut op()).is_ok());
    }
}

#[test]
fn an_item_is_refused_by_where_it_will_be() {
    let workflows = |path: &Path| {
        let shown = path.to_string_lossy().replace('\\', "/");
        shown
            .contains(".github/workflows")
            .then(|| "workflows".to_owned())
    };
    let root = scratch();
    let archive = root.path().join(".github.tar");
    tar_of(&archive, false, &[("workflows/x.yml", b"on: push")]);
    let mut asked = op();
    asked.refuse_with(workflows);
    let error = extract("archive-tests", &archive, &mut asked).unwrap_err();
    assert!(error.contains("workflows"), "{error}");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);

    // The name it ends up with is asked about too.
    let archive = root.path().join("Notes.tar");
    tar_of(&archive, false, &[("a.txt", b"a")]);
    std::fs::create_dir(root.path().join("Notes")).unwrap();
    let mut asked = op();
    asked.refuse_with(|path| {
        path.ends_with("Notes 2/a.txt")
            .then(|| "a second Notes".to_owned())
    });
    assert!(extract("archive-tests", &archive, &mut asked).is_err());
    assert!(!root.path().join("Notes 2").exists());
}

#[cfg(unix)]
#[test]
fn a_link_is_refused_by_its_own_path() {
    let root = scratch();
    let archive = root.path().join("a.tar");
    let mut builder = tar::Builder::new(std::fs::File::create(&archive).unwrap());
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(0);
    builder
        .append_link(&mut header, "AGENTS.md", "notes.txt")
        .unwrap();
    builder.into_inner().unwrap().flush().unwrap();
    let mut asked = op();
    asked.refuse_with(|path| path.ends_with("AGENTS.md").then(|| "agents.md".to_owned()));
    let error = extract("archive-tests", &archive, &mut asked).unwrap_err();
    assert!(error.contains("AGENTS.md"), "{error}");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
}

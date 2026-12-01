use std::path::Path;

use super::*;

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

fn op() -> Op {
    Op::detached("archive-tests", "op")
}

fn names_in(zip: &Path) -> Vec<String> {
    let archive = ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
    let mut names: Vec<String> = archive.file_names().map(str::to_owned).collect();
    names.sort();
    names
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

#[cfg(unix)]
#[test]
fn an_agent_s_archive_leaves_links_out() {
    file_access::disk::allow_disk();
    let root = scratch();
    let folder = root.path().join("Project");
    put(&folder.join("main.rs"), "fn main() {}");
    std::os::unix::fs::symlink("/etc/hosts", folder.join("hosts")).unwrap();
    let dir = CheckedDir::open(root.path(), Access::Write).unwrap();
    let stop = Stop::default();
    let mut progress = |_: u64, _: &str| {};

    let (zip, tally) = pack(
        std::slice::from_ref(&folder),
        &dir,
        Naming::Exact("agent.zip"),
        walk::WalkFor::Agent,
        &stop,
        &mut progress,
    )
    .unwrap();

    assert_eq!(tally.skipped, 1);
    assert_eq!(tally.files, 1);
    assert_eq!(names_in(&zip), vec!["Project/", "Project/main.rs"]);

    let (person, tally) = pack(
        std::slice::from_ref(&folder),
        &dir,
        Naming::KeepBoth("person.zip"),
        walk::WalkFor::Person,
        &stop,
        &mut progress,
    )
    .unwrap();
    assert_eq!(tally.skipped, 0);
    assert!(names_in(&person).contains(&"Project/hosts".to_owned()));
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
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".misty-extract")
        })
        .collect();
    assert!(hidden.is_empty(), "the tool's own folder is gone");

    let broken = root.path().join("broken.tar.xz");
    put(&broken, "not an archive");
    assert!(extract("archive-tests", &broken, &mut op()).is_err());
    assert!(!root.path().join("broken").exists());
}

#[test]
fn a_free_name_is_the_wanted_one_until_it_is_taken() {
    let root = scratch();
    assert_eq!(free_name(root.path(), "a.zip"), root.path().join("a.zip"));
    put(&root.path().join("a.zip"), "");
    assert_eq!(free_name(root.path(), "a.zip"), root.path().join("a 2.zip"));
}

#[test]
fn zip_times_cover_dos_dates_only() {
    assert!(zip_time(None).is_none());
    assert!(zip_time(Some(std::time::UNIX_EPOCH)).is_none());
    let now = zip_time(Some(SystemTime::now())).unwrap();
    assert!(now.year() >= 2024);
}

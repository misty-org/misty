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

#[cfg(unix)]
fn names_in(zip: &Path) -> Vec<String> {
    let archive = ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
    let mut names: Vec<String> = archive.file_names().map(str::to_owned).collect();
    names.sort();
    names
}

#[cfg(unix)]
#[test]
fn an_agent_s_archive_leaves_links_out() {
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

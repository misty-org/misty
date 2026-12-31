use super::*;

#[cfg(unix)]
fn reader(home: &Path) -> Reader {
    let env = [
        (OsString::from("HOME"), home.as_os_str().to_owned()),
        (
            OsString::from("CLAUDE_CODE_TMPDIR"),
            home.as_os_str().to_owned(),
        ),
    ];
    Reader {
        folder: OutputFolder::of(&env, home).unwrap(),
        session: "s1".into(),
        task: "b1".into(),
        file: None,
        at: 0,
        half: Vec::new(),
    }
}

#[cfg(unix)]
#[test]
fn it_reads_on_where_it_stopped_and_only_its_own_session() {
    let home = tempfile::tempdir().unwrap();
    let mut reader = reader(home.path());
    assert_eq!(reader.next(), "");
    let tasks = reader.folder.path.join("project").join("s1").join("tasks");
    std::fs::create_dir_all(&tasks).unwrap();
    let file = tasks.join("b1.output");
    std::fs::write(&file, b"one\ncaf\xc3").unwrap();
    assert_eq!(reader.next(), "one\ncaf");
    std::fs::write(&file, "one\ncafé\n").unwrap();
    assert_eq!(reader.next(), "é\n");
    assert_eq!(reader.next(), "");

    let folder = reader.folder;
    assert!(folder.open("s2", "b1").is_none());
    assert!(folder.open("s1", "../../s1/tasks/b1").is_none());
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_folder_is_never_read() {
    let home = tempfile::tempdir().unwrap();
    let reader = reader(home.path());
    let tasks = reader.folder.path.join("project").join("s1").join("tasks");
    std::fs::create_dir_all(&tasks).unwrap();
    std::fs::write(home.path().join("secret"), "secret").unwrap();
    std::os::unix::fs::symlink(home.path().join("secret"), tasks.join("b1.output")).unwrap();
    assert!(reader.folder.open("s1", "b1").is_none());
}

#[test]
fn a_half_written_character_waits_for_the_rest() {
    let mut bytes = b"a\xf0\x9f\x98".to_vec();
    assert_eq!(half_written(&mut bytes), b"\xf0\x9f\x98");
    assert_eq!(bytes, b"a");
    let mut whole = "é".as_bytes().to_vec();
    assert!(half_written(&mut whole).is_empty());
}

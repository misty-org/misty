use super::*;

#[test]
fn data_kept_under_dot_local_moves_up_beside_it() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    fs::create_dir_all(home.join(".local/data")).unwrap();
    fs::write(home.join(".local/data/misty.db"), b"db").unwrap();
    fs::create_dir_all(home.join(".local/sync")).unwrap();
    fs::write(home.join(".local/sync/state"), b"s").unwrap();
    fs::create_dir_all(home.join("data")).unwrap();
    move_out_of_dot_local(home).unwrap();
    assert_eq!(fs::read(home.join("data/misty.db")).unwrap(), b"db");
    assert_eq!(fs::read(home.join("sync/state")).unwrap(), b"s");
    assert!(!home.join(".local").exists());
    move_out_of_dot_local(home).unwrap();
}

#[test]
fn a_new_folder_that_already_holds_something_is_never_replaced() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    fs::create_dir_all(home.join(".local/data")).unwrap();
    fs::write(home.join(".local/data/misty.db"), b"old").unwrap();
    fs::create_dir_all(home.join("data")).unwrap();
    fs::write(home.join("data/misty.db"), b"new").unwrap();
    move_out_of_dot_local(home).unwrap();
    assert_eq!(fs::read(home.join("data/misty.db")).unwrap(), b"new");
    assert_eq!(fs::read(home.join(".local/data/misty.db")).unwrap(), b"old");
}

#[test]
fn a_homes_layout_version_is_none_until_set_then_the_last_set() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    assert_eq!(layout_version(home).unwrap(), None);
    assert!(!home_data_dir(home).exists());
    set_layout_version(home, 2).unwrap();
    assert_eq!(layout_version(home).unwrap(), Some(2));
    set_layout_version(home, 5).unwrap();
    assert_eq!(layout_version(home).unwrap(), Some(5));
    let fresh = tempfile::tempdir().unwrap();
    fs::create_dir_all(home_data_dir(fresh.path())).unwrap();
    rusqlite::Connection::open(home_data_dir(fresh.path()).join("misty.db"))
        .unwrap()
        .execute_batch("CREATE TABLE other (x INTEGER)")
        .unwrap();
    assert_eq!(layout_version(fresh.path()).unwrap(), None);
}

#[cfg(unix)]
#[test]
fn a_private_directory_is_its_owners_alone_and_never_a_link() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = tempfile::tempdir().unwrap();
    let open = scratch.path().join("open");
    fs::create_dir_all(&open).unwrap();
    fs::set_permissions(&open, fs::Permissions::from_mode(0o755)).unwrap();
    private_directory(&open).unwrap();
    let mode = fs::metadata(&open).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let made = scratch.path().join("made");
    private_directory(&made).unwrap();
    assert_eq!(
        fs::metadata(&made).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let link = scratch.path().join("link");
    std::os::unix::fs::symlink(&open, &link).unwrap();
    assert!(private_directory(&link).is_err());
    let file = scratch.path().join("file");
    fs::write(&file, b"x").unwrap();
    assert!(private_directory(&file).is_err());
    assert!(private_directory(&scratch.path().join("missing/deeper")).is_err());
}

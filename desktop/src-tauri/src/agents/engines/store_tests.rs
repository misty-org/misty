use super::*;
use std::path::Path;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("misty.db"));
    (dir, store)
}

#[test]
fn within_means_the_root_itself_or_below_it() {
    assert!(within(Path::new("/a/b/c"), Path::new("/a/b")));
    assert!(within(Path::new("/a/b"), Path::new("/a/b")));
    assert!(!within(Path::new("/a/bc"), Path::new("/a/b")));
    assert!(!within(Path::new("/a"), Path::new("/a/b")));
}

#[test]
fn a_folder_is_linked_inside_one_of_the_accounts_projects() {
    let (_dir, store) = store();
    add_project(&store, "ana", "/work/app").unwrap();
    assert!(is_linked(&store, "ana", Path::new("/work/app/src")).unwrap());
    assert!(is_linked(&store, "ana", Path::new("/work/app")).unwrap());
    assert!(!is_linked(&store, "ana", Path::new("/work/apple")).unwrap());
    assert!(!is_linked(&store, "lee", Path::new("/work/app/src")).unwrap());
}

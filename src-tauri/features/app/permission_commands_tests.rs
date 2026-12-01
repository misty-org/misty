use super::*;

#[test]
fn a_free_name_is_used_as_it_is() {
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(
        free_name(folder.path(), "notes.txt"),
        folder.path().join("notes.txt")
    );
}

#[test]
fn a_taken_name_gets_the_next_number_before_its_extension() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("notes.txt"), b"").unwrap();
    assert_eq!(
        free_name(folder.path(), "notes.txt"),
        folder.path().join("notes 2.txt")
    );
    std::fs::write(folder.path().join("notes 2.txt"), b"").unwrap();
    assert_eq!(
        free_name(folder.path(), "notes.txt"),
        folder.path().join("notes 3.txt")
    );
}

#[test]
fn a_name_without_a_stem_is_numbered_at_its_end() {
    let folder = tempfile::tempdir().unwrap();
    for name in [".env", "README"] {
        std::fs::write(folder.path().join(name), b"").unwrap();
    }
    assert_eq!(
        free_name(folder.path(), ".env"),
        folder.path().join(".env 2")
    );
    assert_eq!(
        free_name(folder.path(), "README"),
        folder.path().join("README 2")
    );
}

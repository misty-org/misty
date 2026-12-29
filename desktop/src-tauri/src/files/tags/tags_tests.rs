use super::*;

fn tag(name: &str, color: u8) -> FinderTag {
    FinderTag {
        name: name.into(),
        color,
    }
}

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-tags-")
        .tempdir()
        .unwrap()
}

#[cfg(target_os = "macos")]
#[test]
fn a_file_s_tags_live_in_finder_s_own_attribute() {
    let dir = scratch();
    let file = dir.path().join("plan.md");
    std::fs::write(&file, b"x").unwrap();
    assert!(read_tags(&file).is_empty());

    let tags = [tag("Red", 6), tag("Clients", 0), tag("Later", 4)];
    write_tags(&file, &tags).unwrap();
    assert_eq!(read_tags(&file), tags);
    let raw = read_attribute(&file).unwrap();
    assert_eq!(
        plist::parse_strings(&raw).unwrap(),
        ["Red\n6", "Clients", "Later\n4"]
    );

    let folder = DiskFolder::open(dir.path()).unwrap();
    assert_eq!(read_tags_in(&folder, "plan.md", &file), tags);

    write_tags(&file, &[]).unwrap();
    assert!(read_attribute(&file).is_none());
    assert!(read_tags(&file).is_empty());
    write_tags(&file, &[]).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn a_link_is_tagged_itself_never_what_it_points_to() {
    let dir = scratch();
    let target = dir.path().join("target.txt");
    let link = dir.path().join("link.txt");
    std::fs::write(&target, b"x").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();

    write_tags(&link, &[tag("Blue", 4)]).unwrap();
    assert_eq!(read_tags(&link), [tag("Blue", 4)]);
    assert!(read_tags(&target).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn setting_tags_on_many_carries_on_past_one_that_fails() {
    let dir = scratch();
    let first = dir.path().join("a.txt");
    let missing = dir.path().join("gone.txt");
    let last = dir.path().join("b.txt");
    std::fs::write(&first, b"a").unwrap();
    std::fs::write(&last, b"b").unwrap();

    let error = set_tags(
        &[first.clone(), missing.clone(), last.clone()],
        &[tag("Green", 2)],
    )
    .unwrap_err();
    assert!(error.starts_with("gone.txt: "), "{error}");
    assert_eq!(read_tags(&first), [tag("Green", 2)]);
    assert_eq!(read_tags(&last), [tag("Green", 2)]);
    assert!(read_tags(&missing).is_empty());

    set_tags(&[first.clone(), last.clone()], &[]).unwrap();
    assert!(read_tags(&first).is_empty() && read_tags(&last).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn a_damaged_attribute_reads_as_no_tags() {
    let dir = scratch();
    let file = dir.path().join("odd.txt");
    std::fs::write(&file, b"x").unwrap();
    write_attribute(&file, b"not a property list").unwrap();
    assert!(read_tags(&file).is_empty());
}

#[test]
fn a_name_holding_nul_cannot_be_tagged() {
    let error = write_tags(Path::new("/tmp/misty-tags-\0bad"), &[tag("Red", 6)]).unwrap_err();
    assert_ne!(error.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn nothing_is_searched_for_a_blank_tag() {
    assert!(tagged("").unwrap().is_empty());
    assert!(tagged("   ").unwrap().is_empty());
}

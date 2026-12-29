use std::path::Path;

use super::*;

fn put(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

#[test]
fn screenshots_and_videos_are_told_by_name() {
    assert!(is_screenshot("Screenshot 2026-11-30 at 10.00.png"));
    assert!(is_screenshot("Screen Recording 2026.mov"));
    assert!(!is_screenshot("Screenshot notes.txt"));
    assert!(!is_screenshot("holiday.png"));
    assert!(is_video("Clip.MOV"));
    assert!(!is_video("song.mp3"));
    assert!(!is_video("movie"));
}

#[test]
fn a_collection_gathers_a_few_folders_down_and_skips_hidden_ones() {
    let dir = tempfile::Builder::new()
        .prefix("misty-places-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    put(&root.join("a.mp4"));
    put(&root.join("one/two/b.mov"));
    put(&root.join("one/two/three/four/five/deep.mp4"));
    put(&root.join(".hidden/c.mp4"));
    put(&root.join("one/notes.txt"));

    let mut found: Vec<String> = gathered(vec![root.to_path_buf()], &is_video)
        .into_iter()
        .map(|path| {
            path.strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    found.sort();

    assert_eq!(found, vec!["a.mp4", "one/two/b.mov"]);
    assert!(gathered(vec![root.join("missing")], &is_video).is_empty());
}

#[test]
fn free_space_never_exceeds_the_drive() {
    let here = free_space(&std::env::temp_dir()).unwrap();
    assert!(here.total > 0);
    assert!(here.free <= here.total);
    assert!(free_space(Path::new("/no/such/place/at/all")).is_err());
    assert!(matches!(
        collection("music"),
        Err(error) if error == "Misty has no such list."
    ));
}

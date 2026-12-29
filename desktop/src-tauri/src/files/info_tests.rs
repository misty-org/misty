use std::io::Cursor;

use super::*;

fn scratch() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("misty-info-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

#[test]
fn a_picture_s_info_names_its_kind_folder_size_and_owner() {
    let (_dir, root) = scratch();
    let png = root.join("photo.png");
    let mut body = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(7, 3))
        .write_to(&mut body, image::ImageFormat::Png)
        .unwrap();
    std::fs::write(&png, body.into_inner()).unwrap();
    let found = info(&png).unwrap();
    assert_eq!(found.entry.name, "photo.png");
    assert_eq!(found.parent, root.display().to_string());
    let dimensions = found.dimensions.unwrap();
    assert_eq!((dimensions.width, dimensions.height), (7, 3));
    assert_eq!(found.permissions.len(), 9);
    assert!(found.owner.is_some());
    assert!(!found.kind_label.is_empty());

    let folder = info(&root).unwrap();
    assert!(folder.dimensions.is_none());
    assert_eq!(folder.kind_label, "Folder");
    assert!(info(&root.join("missing.txt")).is_err());
}

#[test]
fn a_folder_is_sized_part_by_part_largest_first() {
    let (_dir, root) = scratch();
    std::fs::create_dir_all(root.join("big/inner")).unwrap();
    std::fs::write(root.join("big/one.bin"), vec![0u8; 300]).unwrap();
    std::fs::write(root.join("big/inner/two.bin"), vec![0u8; 200]).unwrap();
    std::fs::write(root.join("small.txt"), b"ab").unwrap();
    let mut op = super::super::progress::Op::detached("window-1", "sizes");
    let parts = size_parts(&root, &mut op).unwrap();
    let shown: Vec<(&str, u64, bool)> = parts
        .iter()
        .map(|part| (part.name.as_str(), part.bytes, part.folder))
        .collect();
    assert_eq!(shown, vec![("big", 500, true), ("small.txt", 2, false)]);
    assert_eq!(parts[0].items, 3);
    assert!(size_parts(&root.join("small.txt"), &mut op).is_err());
}

#[test]
fn only_pictures_are_measured() {
    assert!(is_picture(Some("jpeg")) && !is_picture(Some("pdf")) && !is_picture(None));
}

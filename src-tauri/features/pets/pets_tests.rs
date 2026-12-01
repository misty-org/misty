use super::*;

fn sheet(width: u32, height: u32, alpha: bool, cells: &[(u32, u32)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    if alpha {
        let mut image = image::RgbaImage::new(width, height);
        for (row, column) in cells {
            image.put_pixel(
                column * CELL_WIDTH + 5,
                row * CELL_HEIGHT + 7,
                image::Rgba([1, 2, 3, 255]),
            );
        }
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
    } else {
        image::DynamicImage::ImageRgb8(image::RgbImage::new(width, height))
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
    }
    bytes
}

fn pet_folder(id: &str, sprite: &str, bytes: &[u8]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(
        folder.path().join(MANIFEST_FILE),
        json!({
            "id": id,
            "displayName": format!("Pet {id}"),
            "spriteVersionNumber": 2,
            "spritesheetPath": sprite,
            "author": "someone",
        })
        .to_string(),
    )
    .unwrap();
    let path = folder.path().join(sprite);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    folder
}

#[test]
fn ids_are_short_lowercase_words() {
    assert!(valid_id("a1"));
    assert!(valid_id("9-lives"));
    assert!(!valid_id(""));
    assert!(!valid_id("a"));
    assert!(!valid_id("-cat"));
    assert!(!valid_id(&"a".repeat(65)));
    assert!(!valid_id("cat_dog"));
}

#[test]
fn a_manifest_needs_a_name_and_a_file() {
    let manifest = PetManifest {
        id: "cat".into(),
        display_name: "  ".into(),
        description: String::new(),
        sprite_version_number: 2,
        spritesheet_path: "sheet.png".into(),
        extra: BTreeMap::new(),
    };
    assert_eq!(
        validate_manifest(&manifest).unwrap_err(),
        "This pet has no name."
    );
    let unnamed_file = PetManifest {
        display_name: "Cat".into(),
        spritesheet_path: "".into(),
        ..manifest.clone()
    };
    assert!(validate_manifest(&unnamed_file).is_err());
    let bad_id = PetManifest {
        id: "Cat".into(),
        display_name: "Cat".into(),
        ..manifest
    };
    assert!(validate_manifest(&bad_id)
        .unwrap_err()
        .contains("isn't a valid pet id"));
}

#[test]
fn a_manifest_file_must_exist_be_small_and_parse() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(MANIFEST_FILE);
    assert_eq!(
        read_manifest(&path).unwrap_err(),
        "This folder has no pet.json."
    );
    std::fs::write(&path, "{ nope").unwrap();
    assert!(read_manifest(&path)
        .unwrap_err()
        .starts_with("This pet.json can't be read"));
    std::fs::write(&path, vec![b' '; MAX_MANIFEST_BYTES as usize + 1]).unwrap();
    assert_eq!(
        read_manifest(&path).unwrap_err(),
        "This pet.json is too large."
    );
}

#[test]
fn extra_manifest_fields_are_kept() {
    let folder = pet_folder("extra-cat", "sheet.png", b"x");
    let manifest = read_manifest(&folder.path().join(MANIFEST_FILE)).unwrap();
    assert_eq!(manifest.extra["author"], "someone");
    assert_eq!(manifest.description, "");
}

#[test]
fn a_spritesheet_counts_the_frames_of_each_row() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("sheet.png");
    std::fs::write(
        &path,
        sheet(
            ATLAS_WIDTH,
            ATLAS_HEIGHT,
            true,
            &[(0, 0), (0, 5), (2, 7), (10, 1)],
        ),
    )
    .unwrap();
    let (bytes, frames) = validate_spritesheet(&path).unwrap();
    assert!(!bytes.is_empty());
    assert_eq!(frames.len(), ATLAS_ROWS as usize);
    assert_eq!(frames[0], 6);
    assert_eq!(frames[1], 1);
    assert_eq!(frames[2], 8);
    assert_eq!(frames[10], 2);
}

#[test]
fn a_spritesheet_of_the_wrong_shape_or_without_transparency_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let small = folder.path().join("small.png");
    std::fs::write(&small, sheet(10, 10, true, &[])).unwrap();
    assert_eq!(
        validate_spritesheet(&small).unwrap_err(),
        "A v2 spritesheet is 1536×2288; this one is 10×10."
    );
    let opaque = folder.path().join("opaque.png");
    std::fs::write(&opaque, sheet(ATLAS_WIDTH, ATLAS_HEIGHT, false, &[])).unwrap();
    assert_eq!(
        validate_spritesheet(&opaque).unwrap_err(),
        "A v2 spritesheet needs a transparent background."
    );
    let junk = folder.path().join("junk.png");
    std::fs::write(&junk, b"not an image").unwrap();
    assert!(validate_spritesheet(&junk)
        .unwrap_err()
        .starts_with("This spritesheet can't be read"));
    assert!(validate_spritesheet(&folder.path().join("missing.png")).is_err());
}

#[test]
fn each_picture_kind_has_its_type() {
    assert_eq!(mime_for(Path::new("a.png")), "image/png");
    assert_eq!(mime_for(Path::new("a.jpeg")), "image/jpeg");
    assert_eq!(mime_for(Path::new("a.jpg")), "image/jpeg");
    assert_eq!(mime_for(Path::new("a.gif")), "image/gif");
    assert_eq!(mime_for(Path::new("a.avif")), "image/avif");
    assert_eq!(mime_for(Path::new("a.webp")), "image/webp");
    assert_eq!(mime_for(Path::new("a")), "image/webp");
}

#[test]
fn a_package_needs_its_spritesheet_inside_its_folder() {
    let missing = pet_folder("lost-cat", "sheet.png", b"x");
    std::fs::remove_file(missing.path().join("sheet.png")).unwrap();
    assert_eq!(
        package_metadata(missing.path()).unwrap_err(),
        "This pet's spritesheet is missing."
    );
    let folder = pet_folder("dir-cat", "frames/sheet.png", b"x");
    std::fs::remove_file(folder.path().join("frames/sheet.png")).unwrap();
    std::fs::create_dir(folder.path().join("frames/sheet.png")).unwrap();
    assert_eq!(
        package_metadata(folder.path()).unwrap_err(),
        "This pet's spritesheet is missing."
    );
}

#[cfg(unix)]
#[test]
fn a_spritesheet_linked_from_outside_is_refused() {
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("real.png"), b"x").unwrap();
    let folder = pet_folder("linked-cat", "sheet.png", b"x");
    std::fs::remove_file(folder.path().join("sheet.png")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("real.png"),
        folder.path().join("sheet.png"),
    )
    .unwrap();
    assert_eq!(
        package_metadata(folder.path()).unwrap_err(),
        "The spritesheet must be a file inside the pet's folder."
    );
}

#[test]
fn pets_are_listed_by_name_and_broken_ones_left_out() {
    let root = tempfile::tempdir().unwrap();
    for (folder, id, name) in [("b", "bee-pet", "Zed"), ("a", "ant-pet", "Amy")] {
        let dir = root.path().join(folder);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join(MANIFEST_FILE),
            json!({ "id": id, "displayName": name, "spriteVersionNumber": 2, "spritesheetPath": "s.png" }).to_string(),
        )
        .unwrap();
        std::fs::write(dir.join("s.png"), b"x").unwrap();
    }
    std::fs::create_dir(root.path().join("broken")).unwrap();
    std::fs::write(root.path().join("loose.txt"), b"x").unwrap();
    let names: Vec<String> = list_from_root(root.path())
        .into_iter()
        .map(|pet| pet.display_name)
        .collect();
    assert_eq!(names, ["Amy", "Zed"]);
}

#[test]
fn an_imported_pet_is_copied_into_misty_once() {
    let id = format!("import-test-cat-{}", uuid::Uuid::new_v4().simple());
    let bytes = sheet(ATLAS_WIDTH, ATLAS_HEIGHT, true, &[(0, 0)]);
    let folder = pet_folder(&id, "art/sheet.png", &bytes);
    assert!(package_dir(&id).is_none());
    let imported = import_from(folder.path()).unwrap();
    assert_eq!(imported.id, id);
    assert_eq!(imported.display_name, format!("Pet {id}"));
    let dir = package_dir(&id).unwrap();
    assert_eq!(std::fs::read(dir.join("art/sheet.png")).unwrap(), bytes);
    let (manifest, sprite, _, frames) = package_files(&dir).unwrap();
    assert_eq!(manifest.id, id);
    assert!(sprite.ends_with("art/sheet.png"));
    assert_eq!(frames[0], 1);
    assert!(import_from(folder.path())
        .unwrap_err()
        .contains("already imported"));
    assert!(package_dir(&format!("../{id}")).is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_pet_that_fails_to_import_leaves_nothing_behind() {
    let folder = pet_folder("bad-import-cat", "sheet.png", b"not a picture");
    assert!(import_from(folder.path()).is_err());
    assert!(package_dir("bad-import-cat").is_none());
}

#[test]
fn settings_fill_in_what_is_missing() {
    let settings: PetSettings = serde_json::from_value(json!({ "petId": "cat" })).unwrap();
    assert_eq!(
        settings,
        PetSettings {
            pet_id: "cat".into(),
            ..PetSettings::default()
        }
    );
    assert_eq!(PetSettings::default().scale, 1.0);
    let moved: PetSettings = serde_json::from_value(
        json!({ "enabled": true, "scale": 2.0, "position": { "x": 1.0, "y": 2.0 } }),
    )
    .unwrap();
    assert!(moved.enabled);
    assert_eq!(moved.position, Some(PetPosition { x: 1.0, y: 2.0 }));
}

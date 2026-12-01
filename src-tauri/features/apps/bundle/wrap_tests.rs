use std::io::Write;

use super::*;

struct Root(PathBuf);

impl Root {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("misty-apps-wrap-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in files {
        if name.ends_with('/') {
            writer
                .add_directory(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            continue;
        }
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn wrap() -> Wrap {
    Wrap {
        manifest: serde_json::json!({
            "name": "Demo", "logo": "logo.png", "entry": "index.html", "permissions": ["files"]
        }),
        add_copies: Vec::new(),
        strip_top: false,
        auto_top: false,
        add_files: Vec::new(),
    }
}

fn script(path: &str, content: &str) -> AddFile {
    AddFile {
        path: path.into(),
        content: content.into(),
        source: None,
    }
}

fn wrapped(root: &Root, zip: &[u8], wrap: &Wrap) -> Result<AppManifest, String> {
    install_wrapped(&root.0, "demo", "1.0.0", zip, &sha256_hex(zip), wrap)
}

fn nothing_left(root: &Root) -> bool {
    std::fs::read_dir(&root.0)
        .unwrap()
        .filter_map(Result::ok)
        .all(|entry| !entry.file_name().to_string_lossy().starts_with(".staging-"))
        && !bundle_dir(&root.0, "demo", "1.0.0").unwrap().exists()
}

#[test]
fn what_misty_adds_to_a_release_is_held_to_small_scripts_under_misty() {
    let root = Root::new();
    let zip = zip_of(&[("index.html", b"<html>"), ("misty/bridge.js", b"old")]);
    let cases: [(Vec<AddFile>, &str); 4] = [
        (
            vec![script("misty/a.js", &"x".repeat(MAX_ADDED_BYTES + 1))],
            "The files Misty adds to the app are too large.",
        ),
        (
            vec![script("misty/empty.js", "")],
            "A file Misty adds to an app came without its content.",
        ),
        (
            vec![script("index.js", "1;")],
            "A file Misty adds to an app is a script under misty/.",
        ),
        (
            vec![script("misty/bridge.js", "1;")],
            "The release already has a file where Misty adds one.",
        ),
    ];
    for (add_files, error) in cases {
        let asked = Wrap {
            add_files,
            ..wrap()
        };
        assert_eq!(wrapped(&root, &zip, &asked).unwrap_err(), error);
        assert!(nothing_left(&root));
    }
}

#[test]
fn a_release_that_brings_its_own_manifest_or_a_wrapper_that_isnt_one_is_refused() {
    let root = Root::new();
    let own = zip_of(&[("index.html", b"<html>"), (MANIFEST_FILE, b"{}")]);
    assert_eq!(
        wrapped(&root, &own, &wrap()).unwrap_err(),
        "The release already has a misty-app.json, which Misty adds."
    );
    let plain = zip_of(&[("index.html", b"<html>")]);
    let listed = Wrap {
        manifest: serde_json::json!(["not", "an", "object"]),
        ..wrap()
    };
    assert_eq!(
        wrapped(&root, &plain, &listed).unwrap_err(),
        "The catalog's manifest isn't an object."
    );
    assert!(nothing_left(&root));
}

#[test]
fn copies_that_leave_the_folder_are_refused_and_missing_ones_skipped() {
    let root = Root::new();
    let zip = zip_of(&[("index.html", b"<html>"), ("dist/app.js", b"1")]);
    let escaping = Wrap {
        add_copies: vec![AddCopy {
            from: "../secrets".into(),
            to: "dist/secrets".into(),
        }],
        ..wrap()
    };
    assert_eq!(
        wrapped(&root, &zip, &escaping).unwrap_err(),
        "A copy the catalog asks for names a path that leaves the app's folder."
    );
    let skipped = Wrap {
        add_copies: vec![
            AddCopy {
                from: "missing".into(),
                to: "anywhere".into(),
            },
            AddCopy {
                from: "dist/app.js".into(),
                to: "index.html".into(),
            },
            AddCopy {
                from: "dist".into(),
                to: "copied/dist".into(),
            },
        ],
        ..wrap()
    };
    let manifest = wrapped(&root, &zip, &skipped).unwrap();
    assert_eq!(
        (manifest.id.as_str(), manifest.version.as_str()),
        ("demo", "1.0.0")
    );
    let dir = bundle_dir(&root.0, "demo", "1.0.0").unwrap();
    assert_eq!(std::fs::read(dir.join("index.html")).unwrap(), b"<html>");
    assert_eq!(std::fs::read(dir.join("copied/dist/app.js")).unwrap(), b"1");
    assert!(!dir.join("anywhere").exists());
}

#[test]
fn a_releases_top_folder_is_found_past_the_macos_resource_folder() {
    let root = Root::new();
    let zip = zip_of(&[
        ("__MACOSX/", b""),
        ("__MACOSX/._index.html", b"junk"),
        ("demo-1.0.0/", b""),
        ("demo-1.0.0/index.html", b"<html>"),
        ("demo-1.0.0/assets/app.js", b"1"),
    ]);
    let stripped = Wrap {
        strip_top: true,
        ..wrap()
    };
    wrapped(&root, &zip, &stripped).unwrap();
    let dir = bundle_dir(&root.0, "demo", "1.0.0").unwrap();
    assert!(dir.join("index.html").is_file());
    assert!(dir.join("assets/app.js").is_file());
    assert!(!dir.join("demo-1.0.0").exists());
    let scattered = zip_of(&[("index.html", b"<html>"), ("other/app.js", b"1")]);
    assert_eq!(
        wrapped(&root, &scattered, &stripped).unwrap_err(),
        "The release's files aren't all in one folder."
    );
}

#[test]
fn a_zip_holding_a_link_or_not_a_zip_at_all_installs_nothing() {
    let root = Root::new();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .add_symlink(
            "index.html",
            "/etc/passwd",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    let linked = writer.finish().unwrap().into_inner();
    assert_eq!(
        wrapped(&root, &linked, &wrap()).unwrap_err(),
        "The app's zip holds a link, which a bundle may not."
    );
    let junk = b"not a zip".to_vec();
    assert_eq!(
        wrapped(&root, &junk, &wrap()).unwrap_err(),
        "The app's download isn't a zip file."
    );
    assert!(nothing_left(&root));
}

#[test]
fn old_versions_go_and_the_kept_one_stays() {
    let root = Root::new();
    for version in ["1.0.0", "1.1.0", "2.0.0"] {
        std::fs::create_dir_all(root.0.join("demo").join(version)).unwrap();
    }
    std::fs::write(root.0.join("demo").join("notes.txt"), b"kept").unwrap();
    remove_other_versions(&root.0, "demo", "1.1.0").unwrap();
    let mut left: Vec<String> = std::fs::read_dir(root.0.join("demo"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["1.1.0", "notes.txt"]);
    assert!(remove_other_versions(&root.0, "../demo", "1.1.0").is_err());
    assert!(remove_other_versions(&root.0, "demo", "../x").is_err());
    assert!(remove_other_versions(&root.0, "absent", "1.0.0").is_ok());
    remove_all_versions(&root.0, "demo").unwrap();
    assert!(!root.0.join("demo").exists());
    assert!(remove_all_versions(&root.0, "demo").is_ok());
    assert!(remove_all_versions(&root.0, "..").is_err());
}

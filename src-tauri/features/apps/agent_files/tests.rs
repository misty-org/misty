use super::*;

fn folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let real = fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(real.join("pages")).unwrap();
    std::fs::write(real.join("pages/one.pdf"), b"%PDF").unwrap();
    (dir, real)
}

#[test]
fn a_file_is_found_by_its_path_in_the_working_folder_or_its_full_path() {
    let (_dir, real) = folder();
    let found = inside(&real, "  pages/one.pdf ").unwrap();
    assert_eq!(found, real.join("pages/one.pdf"));
    let full = real.join("pages/one.pdf");
    assert_eq!(inside(&real, full.to_str().unwrap()).unwrap(), found);
    assert_eq!(inside(&real, "pages/../pages/one.pdf").unwrap(), found);
}

#[test]
fn files_outside_the_folder_missing_or_not_files_are_refused() {
    let (_dir, real) = folder();
    let outside = tempfile::NamedTempFile::new().unwrap();
    let outside = outside.path().to_str().unwrap().to_string();
    assert!(inside(&real, &outside)
        .unwrap_err()
        .contains("is outside your working folder"));
    assert!(inside(&real, "../elsewhere.pdf")
        .unwrap_err()
        .contains("isn't in your working folder"));
    assert_eq!(inside(&real, "pages").unwrap_err(), "pages isn't a file.");
    assert_eq!(
        inside(&real, "   ").unwrap_err(),
        "Name a file in your working folder."
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, real.join("link.pdf")).unwrap();
        assert!(inside(&real, "link.pdf")
            .unwrap_err()
            .contains("is outside your working folder"));
    }
}

#[test]
fn a_run_without_a_working_folder_hands_over_and_saves_nothing() {
    let none: Vec<String> = Vec::new();
    assert_eq!(
        read("no-such-run", &none).err().unwrap(),
        "Name at least one file."
    );
    let many: Vec<String> = (0..=MOST_FILES).map(|n| format!("{n}.pdf")).collect();
    assert_eq!(
        read("no-such-run", &many).err().unwrap(),
        format!("Hand over at most {MOST_FILES} files at once.")
    );
    assert_eq!(
        read("no-such-run", &["a.pdf".to_string()]).err().unwrap(),
        "Your files come from your working folder, and this run has none."
    );
    assert_eq!(
        save("no-such-run", "./page.pdf", b"x").unwrap_err(),
        "Files are saved into your working folder, and this run has none."
    );
}

#[test]
fn a_save_must_name_a_path_inside_the_folder() {
    for asked in [
        "",
        "  ",
        "/etc/page.pdf",
        "../page.pdf",
        "pages/../../page.pdf",
    ] {
        assert_eq!(
            save("no-such-run", asked, b"x").unwrap_err(),
            "Name the file by a path inside your working folder, such as page.pdf.",
            "{asked:?}"
        );
    }
}

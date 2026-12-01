use super::*;

fn package(sha256: &str, kind: &str, folder: Option<&str>) -> Package {
    Package {
        url: "https://example.com/model.tar.bz2".into(),
        sha256: sha256.into(),
        size: 1,
        kind: kind.into(),
        folder: folder.map(str::to_owned),
        mirror: None,
    }
}

fn finish_install(package: &Package) {
    let dir = package_dir(package).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(COMPLETE), b"").unwrap();
}

#[test]
fn a_package_lives_under_the_first_sixteen_characters_of_its_checksum() {
    let item = package("0123456789abcdef0123", "file", None);
    assert_eq!(package_key(&item), "0123456789abcdef");
    assert!(package_dir(&item)
        .unwrap()
        .ends_with("models/0123456789abcdef"));
}

#[test]
fn an_archive_keeps_its_files_in_its_folder() {
    let archive = package("aaaa000000000000", "tar.bz2", Some("whisper-tiny"));
    assert_eq!(
        files_dir(&archive).unwrap(),
        package_dir(&archive).unwrap().join("whisper-tiny")
    );
    let file = package("aaaa000000000000", "file", Some("ignored"));
    assert_eq!(files_dir(&file).unwrap(), package_dir(&file).unwrap());
}

#[test]
fn a_package_is_installed_only_once_marked_complete() {
    let item = package("bbbb111111111111", "file", None);
    assert!(!installed(&item));
    std::fs::create_dir_all(package_dir(&item).unwrap()).unwrap();
    assert!(!installed(&item));
    finish_install(&item);
    assert!(installed(&item));
}

#[test]
fn a_model_is_outdated_while_its_older_install_is_still_there() {
    let current = package("cccc222222222222", "file", None);
    let mut pins = HashMap::new();
    assert!(!outdated("model-a", &current, &pins));
    pins.insert("model-a".to_owned(), "CCCC222222222222".to_owned());
    assert!(!outdated("model-a", &current, &pins));
    pins.insert("model-a".to_owned(), "dddd333333333333".to_owned());
    assert!(!outdated("model-a", &current, &pins));
    finish_install(&package("dddd333333333333", "file", None));
    assert!(outdated("model-a", &current, &pins));
}

#[test]
fn pins_are_saved_and_removed() {
    set_pin("speech-models-test-pin", Some("eeee"));
    assert_eq!(
        pins().get("speech-models-test-pin").map(String::as_str),
        Some("eeee")
    );
    set_pin("speech-models-test-pin", None);
    assert!(!pins().contains_key("speech-models-test-pin"));
}

#[test]
fn the_sample_recording_prefers_english_then_the_first() {
    let dir = tempfile::tempdir().unwrap();
    assert!(sample_recording(dir.path()).is_none());
    let wavs = dir.path().join("test_wavs");
    std::fs::create_dir_all(&wavs).unwrap();
    for name in ["b.wav", "a.wav", "notes.txt"] {
        std::fs::write(wavs.join(name), b"").unwrap();
    }
    assert_eq!(sample_recording(dir.path()).unwrap(), wavs.join("a.wav"));
    std::fs::write(wavs.join("en-1.wav"), b"").unwrap();
    assert_eq!(sample_recording(dir.path()).unwrap(), wavs.join("en-1.wav"));
}

#[test]
fn the_machine_is_measured() {
    let measured = machine();
    assert!(measured.cores >= 1);
    assert!(measured.memory_mb > 0);
}

use super::*;

#[test]
fn asset_mutation_requires_an_explicit_draft() {
    assert!(validate_draft_metadata(&serde_json::json!({"isDraft": true})).is_ok());
    assert!(validate_draft_metadata(&serde_json::json!({"isDraft": false})).is_err());
    assert!(validate_draft_metadata(&serde_json::json!({})).is_err());
}
use chrono::Utc;

#[test]
fn version_normalization_is_strict() {
    assert_eq!(normalize_version("misty-v0.2.1").unwrap(), "0.2.1");
    assert!(normalize_version("../0.2.1").is_err());
}

#[test]
fn platform_manifest_cannot_mix_source_revisions() {
    let release = ReleaseManifest {
        version: "0.2.1".to_owned(),
        tag: "misty-v0.2.1".to_owned(),
        source_commit: "source-a".to_owned(),
        cli_version: "0.1.0".to_owned(),
        config_sha256: "config".to_owned(),
        created_at: Utc::now(),
        platforms: vec!["windows-x86_64".to_owned()],
        build_environment: Default::default(),
    };
    let mut platform = PlatformManifest {
        version: release.version.clone(),
        tag: release.tag.clone(),
        source_commit: release.source_commit.clone(),
        platform: "windows-x86_64".to_owned(),
        updater_asset: "Misty.exe".to_owned(),
        signature_asset: "Misty.exe.sig".to_owned(),
        files: vec![],
    };
    assert!(verify_platform_identity(&release, &platform).is_ok());
    platform.source_commit = "source-b".to_owned();
    assert!(verify_platform_identity(&release, &platform).is_err());
}

#[test]
fn release_requires_a_supported_unique_platform_set() {
    let release = |platforms: Vec<&str>| ReleaseManifest {
        version: "0.2.1".to_owned(),
        tag: "misty-v0.2.1".to_owned(),
        source_commit: "source-a".to_owned(),
        cli_version: "0.1.0".to_owned(),
        config_sha256: "config".to_owned(),
        created_at: Utc::now(),
        platforms: platforms.into_iter().map(str::to_owned).collect(),
        build_environment: Default::default(),
    };

    assert!(validate_release_platforms(&release(vec![MACOS_PLATFORM])).is_ok());
    assert!(validate_release_platforms(&release(vec![WINDOWS_PLATFORM])).is_ok());
    assert!(validate_release_platforms(&release(vec![MACOS_PLATFORM, WINDOWS_PLATFORM])).is_ok());
    assert!(validate_release_platforms(&release(vec![])).is_err());
    assert!(validate_release_platforms(&release(vec![MACOS_PLATFORM, MACOS_PLATFORM])).is_err());
    assert!(validate_release_platforms(&release(vec!["freebsd-x86_64"])).is_err());
    assert!(validate_release_platforms(&release(vec!["freebsd-x86_64"])).is_err());
}

#[test]
fn annotated_source_tags_resolve_to_their_commit() {
    let directory = tempfile::tempdir().unwrap();
    CommandSpec::new("git")
        .args(["init", "--quiet"])
        .run(directory.path())
        .unwrap();
    CommandSpec::new("git")
        .args(["config", "user.name", "Misty Test"])
        .run(directory.path())
        .unwrap();
    CommandSpec::new("git")
        .args(["config", "user.email", "misty-test@example.invalid"])
        .run(directory.path())
        .unwrap();
    fs::write(directory.path().join("README.md"), "test\n").unwrap();
    CommandSpec::new("git")
        .args(["add", "README.md"])
        .run(directory.path())
        .unwrap();
    CommandSpec::new("git")
        .args(["commit", "--quiet", "-m", "test"])
        .run(directory.path())
        .unwrap();
    CommandSpec::new("git")
        .args(["tag", "-a", "misty-v0.1.0", "-m", "Misty 0.1.0"])
        .run(directory.path())
        .unwrap();

    let head = CommandSpec::new("git")
        .args(["rev-parse", "HEAD"])
        .capture(directory.path())
        .unwrap();
    assert_eq!(
        source_tag_commit(directory.path(), "misty-v0.1.0").unwrap(),
        head.trim()
    );
}

#[test]
fn versions_keep_the_rules_the_pattern_had() {
    for good in ["1.2.3", "0.1.0-beta.1", "10.0.0-rc-1"] {
        assert!(valid_version(good), "{good}");
    }
    for bad in [
        "1.2",
        "1.2.3.4",
        "1..3",
        "v1.2.3",
        "1.2.3-",
        "1.2.3-a b",
        "",
    ] {
        assert!(!valid_version(bad), "{bad}");
    }
}

#[test]
fn reads_only_the_package_version_from_a_manifest() {
    let manifest = "[workspace]\nversion = \"9.9.9\"\n[package]\nname = \"x\"\nversion = \"1.2.3\" # note\n[dependencies]\nversion = \"0\"\n";
    assert_eq!(cargo_package_version(manifest).as_deref(), Some("1.2.3"));
    assert_eq!(
        cargo_package_version("[dependencies]\nversion = \"1\"\n"),
        None
    );
}

use crate::release::tests::{app, manifest};

#[test]
fn versions_may_carry_a_prefix_and_spaces() {
    assert_eq!(normalize_version(" v1.2.3 ").unwrap(), "1.2.3");
    assert_eq!(
        normalize_version("misty-v1.2.3-beta.1").unwrap(),
        "1.2.3-beta.1"
    );
    assert_eq!(normalize_version("1.2.3").unwrap(), "1.2.3");
    assert!(normalize_version("v1.2").is_err());
}

#[test]
fn every_version_file_must_name_the_release() {
    let app = app("1.2.3");
    verify_versions(&app.workspace, "1.2.3").unwrap();
    let error = verify_versions(&app.workspace, "1.2.4")
        .unwrap_err()
        .to_string();
    assert!(error.contains("package.json=1.2.3"));
    assert!(error.contains("desktop/src-tauri/Cargo.toml=1.2.3"));
    app.fake.write(
        "desktop/src-tauri/Cargo.toml",
        "[package]\nname = \"misty\"\n",
    );
    let error = verify_versions(&app.workspace, "1.2.3")
        .unwrap_err()
        .to_string();
    assert!(error.contains("desktop/src-tauri/Cargo.toml=missing"));
    assert!(!error.contains("package.json"));
}

#[test]
fn a_release_starts_only_from_a_clean_synchronized_main() {
    let app = app("1.2.3");
    require_release_checkout(&app.workspace, true).unwrap();

    app.fake.write("notes.txt", "dirty");
    assert!(require_release_checkout(&app.workspace, false)
        .unwrap_err()
        .to_string()
        .contains("clean"));
    fs::remove_file(app.fake.path("notes.txt")).unwrap();

    app.fake.write("notes.txt", "committed");
    crate::test_support::commit_all(&app.fake.root, "ahead");
    assert!(require_release_checkout(&app.workspace, false)
        .unwrap_err()
        .to_string()
        .contains("not synchronized"));

    app.fake.git(&["checkout", "-q", "-b", "feature"]);
    assert!(require_release_checkout(&app.workspace, false)
        .unwrap_err()
        .to_string()
        .contains("found feature"));
}

#[test]
fn a_source_tag_is_made_once_and_never_moved() {
    let app = app("1.2.3");
    let release = app.manifest("1.2.3", &[MACOS_PLATFORM]);
    ensure_source_tag(&app.workspace, &release).unwrap();
    assert_eq!(
        source_tag_commit(&app.fake.root, "misty-v1.2.3").unwrap(),
        app.head()
    );
    assert!(app
        .fake
        .git(&["ls-remote", "--tags", "origin"])
        .contains("refs/tags/misty-v1.2.3"));
    ensure_source_tag(&app.workspace, &release).unwrap();
    let mut moved = release.clone();
    moved.source_commit = "0".repeat(40);
    assert!(ensure_source_tag(&app.workspace, &moved)
        .unwrap_err()
        .to_string()
        .contains("already points to another commit"));
}

#[test]
fn a_draft_is_created_once_then_receives_the_manifest_again() {
    let app = app("1.2.3-beta.1");
    let release = app.manifest("1.2.3-beta.1", &[MACOS_PLATFORM]);
    let path = app.fake.write("manifest.json", "{}");
    app.fake.fail("gh-release-view", 1);
    create_or_update_draft(&app.workspace, &release, &path).unwrap();
    let calls = app.fake.calls();
    let created = calls
        .iter()
        .find(|call| call.starts_with("gh release create misty-v1.2.3-beta.1"))
        .unwrap();
    assert!(created.contains("--draft --prerelease=true"));
    assert!(created.ends_with("manifest.json"));

    let app = crate::release::tests::app("1.2.3");
    let release = app.manifest("1.2.3", &[MACOS_PLATFORM]);
    let path = app.fake.write("manifest.json", "{}");
    app.fake.answer("gh-release-view", r#"{"isDraft":true}"#);
    create_or_update_draft(&app.workspace, &release, &path).unwrap();
    assert!(app.fake.called("gh release upload misty-v1.2.3"));
    assert!(!app.fake.called("gh release create"));
}

#[test]
fn a_missing_manifest_is_downloaded_from_the_draft() {
    let app = app("1.2.3");
    assert!(load_manifest(&app.workspace, "1.2.3", false).is_err());
    assert!(!app.fake.called("gh"));
    assert!(load_manifest(&app.workspace, "1.2.3", true).is_err());
    assert!(app.fake.called(&format!(
        "gh release download misty-v1.2.3 --repo {PUBLIC_REPOSITORY} --pattern {RELEASE_MANIFEST_NAME}"
    )));
    let release = app.manifest("1.2.3", &[MACOS_PLATFORM]);
    app.save_manifest(&release);
    assert_eq!(
        load_manifest(&app.workspace, "1.2.3", true)
            .unwrap()
            .platforms,
        [MACOS_PLATFORM]
    );
    app.save_manifest(&manifest("1.2.3", &[]));
    assert!(load_manifest(&app.workspace, "1.2.3", false).is_err());
}

#[test]
fn a_build_must_come_from_the_release_commit_and_a_clean_checkout() {
    let app = app("1.2.3");
    let release = app.manifest("1.2.3", &[MACOS_PLATFORM]);
    verify_build_identity(&app.workspace, &release).unwrap();
    let mut other = release.clone();
    other.source_commit = "other".to_owned();
    assert!(verify_build_identity(&app.workspace, &other)
        .unwrap_err()
        .to_string()
        .contains("release source commit"));
    app.fake.write("notes.txt", "dirty");
    assert!(verify_build_identity(&app.workspace, &release)
        .unwrap_err()
        .to_string()
        .contains("clean"));
}

#[test]
fn assets_change_only_on_a_draft() {
    let app = app("1.2.3");
    assert!(gh_upload(&app.workspace, "misty-v1.2.3", &[])
        .unwrap_err()
        .to_string()
        .contains("no release files"));
    app.fake.answer("gh-release-view", r#"{"isDraft":false}"#);
    let file = app.fake.write("one.txt", "1");
    assert!(gh_upload(&app.workspace, "misty-v1.2.3", std::slice::from_ref(&file)).is_err());
    assert!(gh_delete_asset(&app.workspace, "misty-v1.2.3", "one.txt").is_err());
    assert!(!app.fake.called("gh release upload"));
    assert!(!app.fake.called("gh release delete-asset"));

    app.fake.answer("gh-release-view", r#"{"isDraft":true}"#);
    gh_upload(&app.workspace, "misty-v1.2.3", &[file]).unwrap();
    gh_delete_asset(&app.workspace, "misty-v1.2.3", "one.txt").unwrap();
    assert!(app.fake.called(&format!(
        "gh release delete-asset misty-v1.2.3 one.txt --repo {PUBLIC_REPOSITORY} --yes"
    )));
}

#[test]
fn a_platform_manifest_must_name_a_platform_of_the_release() {
    let release = manifest("1.2.3", &[MACOS_PLATFORM]);
    let platform = PlatformManifest {
        version: release.version.clone(),
        tag: release.tag.clone(),
        source_commit: release.source_commit.clone(),
        platform: WINDOWS_PLATFORM.to_owned(),
        updater_asset: String::new(),
        signature_asset: String::new(),
        files: vec![],
    };
    assert!(verify_platform_identity(&release, &platform).is_err());
}

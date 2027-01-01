use super::*;

#[test]
fn updater_maps_each_mac_build_to_its_own_architecture() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("mac.sig"), "mac-signature").unwrap();
    fs::write(directory.path().join("intel.sig"), "intel-signature").unwrap();
    fs::write(directory.path().join("windows.sig"), "windows-signature").unwrap();
    fs::write(directory.path().join("arm.sig"), "arm-signature").unwrap();
    let release = ReleaseManifest {
        version: "0.2.0".to_owned(),
        tag: "misty-v0.2.0".to_owned(),
        source_commit: "source".to_owned(),
        cli_version: "0.1.0".to_owned(),
        config_sha256: "hash".to_owned(),
        created_at: Utc::now(),
        platforms: vec![],
        build_environment: Default::default(),
    };
    let platform = |name: &str, updater: &str, signature: &str| PlatformManifest {
        version: release.version.clone(),
        tag: release.tag.clone(),
        platform: name.to_owned(),
        source_commit: release.source_commit.clone(),
        updater_asset: updater.to_owned(),
        signature_asset: signature.to_owned(),
        files: vec![],
    };
    let latest = latest_json(
        &release,
        &[
            platform(MACOS_PLATFORM, "Misty_arm64.tar.gz", "mac.sig"),
            platform(MACOS_INTEL_PLATFORM, "Misty_x86_64.tar.gz", "intel.sig"),
            platform(WINDOWS_PLATFORM, "Misty.exe", "windows.sig"),
            platform(WINDOWS_ARM_PLATFORM, "Misty-arm64.exe", "arm.sig"),
        ],
        directory.path(),
    )
    .unwrap();
    assert!(latest["platforms"]["darwin-aarch64"]["url"]
        .as_str()
        .unwrap()
        .ends_with("/Misty_arm64.tar.gz"));
    assert_eq!(
        latest["platforms"]["darwin-x86_64"]["signature"],
        "intel-signature"
    );
    assert!(latest["platforms"]["windows-x86_64"].is_object());
    assert_eq!(
        latest["platforms"]["windows-aarch64"]["signature"],
        "arm-signature"
    );
}

#[test]
fn updater_metadata_contains_only_selected_platforms() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("mac.sig"), "mac-signature").unwrap();
    let release = ReleaseManifest {
        version: "0.2.0".to_owned(),
        tag: "misty-v0.2.0".to_owned(),
        source_commit: "source".to_owned(),
        cli_version: "0.1.0".to_owned(),
        config_sha256: "hash".to_owned(),
        created_at: Utc::now(),
        platforms: vec![MACOS_PLATFORM.to_owned()],
        build_environment: Default::default(),
    };
    let mac = PlatformManifest {
        version: release.version.clone(),
        tag: release.tag.clone(),
        platform: MACOS_PLATFORM.to_owned(),
        source_commit: release.source_commit.clone(),
        updater_asset: "Misty.tar.gz".to_owned(),
        signature_asset: "mac.sig".to_owned(),
        files: vec![],
    };
    let latest = latest_json(&release, &[mac], directory.path()).unwrap();
    assert!(latest["platforms"]["darwin-aarch64"].is_object());
    assert!(latest["platforms"].get("darwin-x86_64").is_none());
    assert!(latest["platforms"].get("windows-x86_64").is_none());
}

#[test]
fn platform_only_release_rejects_stale_assets() {
    let directory = tempfile::tempdir().unwrap();
    let release = ReleaseManifest {
        version: "0.2.0".to_owned(),
        tag: "misty-v0.2.0".to_owned(),
        source_commit: "source".to_owned(),
        cli_version: "0.1.0".to_owned(),
        config_sha256: "hash".to_owned(),
        created_at: Utc::now(),
        platforms: vec![MACOS_PLATFORM.to_owned()],
        build_environment: Default::default(),
    };
    let manifest = PlatformManifest {
        version: release.version.clone(),
        tag: release.tag.clone(),
        platform: MACOS_PLATFORM.to_owned(),
        source_commit: release.source_commit.clone(),
        updater_asset: "Misty.app.tar.gz".to_owned(),
        signature_asset: "Misty.app.tar.gz.sig".to_owned(),
        files: vec![],
    };
    for name in [
        RELEASE_MANIFEST_NAME,
        "bundle-size.json",
        "misty-web.cdx.json",
        "misty-rust.cdx.json",
        "THIRD_PARTY_NOTICES.md",
        "release-macos-aarch64.json",
        "SHA256SUMS-macos-aarch64",
    ] {
        fs::write(directory.path().join(name), "").unwrap();
    }
    assert!(
        reject_unexpected_assets(directory.path(), &release, std::slice::from_ref(&manifest))
            .is_ok()
    );
    fs::write(directory.path().join("Misty_0.2.0_x64-setup.exe"), "").unwrap();
    assert!(reject_unexpected_assets(directory.path(), &release, &[manifest]).is_err());
}

#[test]
fn minimal_macos_release_keeps_only_installer_updater_and_metadata() {
    let directory = tempfile::tempdir().unwrap();
    let dmg = "Misty_0.2.0_aarch64.dmg";
    let updater = "Misty.app.tar.gz";
    fs::write(directory.path().join(dmg), "dmg").unwrap();
    fs::write(directory.path().join(updater), "updater").unwrap();
    let latest = json!({ "version": "0.2.0", "platforms": {} });
    fs::write(
        directory.path().join("latest.json"),
        serde_json::to_vec_pretty(&latest).unwrap(),
    )
    .unwrap();
    let record = |name: &str| super::super::model::ArtifactRecord {
        name: name.to_owned(),
        sha256: artifacts::sha256(&directory.path().join(name)).unwrap(),
        bytes: fs::metadata(directory.path().join(name)).unwrap().len(),
    };
    let manifest = PlatformManifest {
        version: "0.2.0".to_owned(),
        tag: "misty-v0.2.0".to_owned(),
        platform: MACOS_PLATFORM.to_owned(),
        source_commit: "source".to_owned(),
        updater_asset: updater.to_owned(),
        signature_asset: format!("{updater}.sig"),
        files: vec![record(dmg), record(updater)],
    };

    assert_eq!(
        public_asset_names(std::slice::from_ref(&manifest)).unwrap(),
        BTreeSet::from([dmg.to_owned(), updater.to_owned(), "latest.json".to_owned()])
    );
    public_release(directory.path(), &[manifest], &latest).unwrap();
}

#[test]
fn minimal_release_rejects_extra_or_modified_assets() {
    let directory = tempfile::tempdir().unwrap();
    let updater = "Misty.exe";
    let msi = "Misty.msi";
    fs::write(directory.path().join(updater), "installer").unwrap();
    fs::write(directory.path().join(msi), "msi").unwrap();
    let latest = json!({ "version": "0.2.0", "platforms": {} });
    fs::write(
        directory.path().join("latest.json"),
        serde_json::to_vec_pretty(&latest).unwrap(),
    )
    .unwrap();
    let record = |name: &str| super::super::model::ArtifactRecord {
        name: name.to_owned(),
        sha256: artifacts::sha256(&directory.path().join(name)).unwrap(),
        bytes: fs::metadata(directory.path().join(name)).unwrap().len(),
    };
    let manifest = PlatformManifest {
        version: "0.2.0".to_owned(),
        tag: "misty-v0.2.0".to_owned(),
        platform: WINDOWS_PLATFORM.to_owned(),
        source_commit: "source".to_owned(),
        updater_asset: updater.to_owned(),
        signature_asset: format!("{updater}.sig"),
        files: vec![record(updater), record(msi)],
    };

    fs::write(directory.path().join("SHA256SUMS"), "extra").unwrap();
    assert!(public_release(directory.path(), std::slice::from_ref(&manifest), &latest).is_err());
    fs::remove_file(directory.path().join("SHA256SUMS")).unwrap();
    fs::write(directory.path().join(updater), "modified").unwrap();
    assert!(public_release(directory.path(), &[manifest], &latest).is_err());
}

use crate::release::tests::{app, encoded, locked, manifest, signed_platform, SIGNATURE};

fn platform(name: &str, files: &[&str], updater: &str) -> PlatformManifest {
    PlatformManifest {
        version: "0.2.0".to_owned(),
        tag: "misty-v0.2.0".to_owned(),
        platform: name.to_owned(),
        source_commit: "source".to_owned(),
        updater_asset: updater.to_owned(),
        signature_asset: format!("{updater}.sig"),
        files: files
            .iter()
            .map(|name| super::super::model::ArtifactRecord {
                name: (*name).to_owned(),
                sha256: String::new(),
                bytes: 0,
            })
            .collect(),
    }
}

#[test]
fn local_platforms_verify_their_files_and_updater_signature() {
    let app = app("0.2.0");
    let release = app.manifest("0.2.0", &[MACOS_PLATFORM]);
    let root = state::release_root(&app.workspace, "0.2.0").join(MACOS_PLATFORM);
    let _guard = locked();
    std::env::set_var(
        "TAURI_SIGNING_PUBLIC_KEY",
        encoded(super::super::tests::PUBLIC_KEY),
    );
    assert!(local_platforms(&app.workspace, &release).is_err());
    let manifest = signed_platform(
        &root,
        &release,
        MACOS_PLATFORM,
        "Misty.app.tar.gz",
        "Misty.dmg",
    );
    local_platforms(&app.workspace, &release).unwrap();

    std::env::set_var("TAURI_SIGNING_PUBLIC_KEY", super::super::tests::PUBLIC_KEY);
    downloaded_files(&root, &manifest).unwrap();

    fs::write(root.join("Misty.dmg"), "changed").unwrap();
    assert!(downloaded_files(&root, &manifest)
        .unwrap_err()
        .to_string()
        .contains("failed verification"));
    fs::remove_file(root.join("Misty.dmg")).unwrap();
    assert!(downloaded_files(&root, &manifest)
        .unwrap_err()
        .to_string()
        .contains("missing Misty.dmg"));
}

#[test]
fn an_updater_must_carry_a_valid_signature() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let release = manifest("0.2.0", &[WINDOWS_PLATFORM]);
    let _guard = locked();
    std::env::set_var(
        "TAURI_SIGNING_PUBLIC_KEY",
        encoded(super::super::tests::PUBLIC_KEY),
    );
    let mut signed = signed_platform(root, &release, WINDOWS_PLATFORM, "Misty.exe", "Misty.exe");
    signed.files.clear();
    downloaded_files(root, &signed).unwrap();

    fs::write(root.join("Misty.exe.sig"), "  \n").unwrap();
    assert!(downloaded_files(root, &signed)
        .unwrap_err()
        .to_string()
        .contains("signature is empty"));

    fs::write(root.join("Misty.exe.sig"), encoded(SIGNATURE)).unwrap();
    fs::write(root.join("Misty.exe"), "Test").unwrap();
    assert!(downloaded_files(root, &signed).is_err());

    fs::write(root.join("Misty.exe"), "test").unwrap();
    std::env::set_var("TAURI_SIGNING_PUBLIC_KEY", "not a key");
    assert!(downloaded_files(root, &signed).is_err());
}

#[test]
fn shared_metadata_needs_every_report() {
    let directory = tempfile::tempdir().unwrap();
    let names = [
        RELEASE_MANIFEST_NAME,
        "bundle-size.json",
        "misty-web.cdx.json",
        "misty-rust.cdx.json",
        "THIRD_PARTY_NOTICES.md",
    ];
    for name in &names[..4] {
        fs::write(directory.path().join(name), "").unwrap();
    }
    assert!(shared_metadata(directory.path())
        .unwrap_err()
        .to_string()
        .contains("THIRD_PARTY_NOTICES.md"));
    fs::write(directory.path().join(names[4]), "").unwrap();
    shared_metadata(directory.path()).unwrap();
}

#[test]
fn public_assets_are_one_installer_and_the_updater_per_platform() {
    let x64 = platform(
        WINDOWS_PLATFORM,
        &["Misty-x64.exe", "Misty-x64.exe.sig", "Misty-x64.msi"],
        "Misty-x64.exe",
    );
    let arm = platform(
        WINDOWS_ARM_PLATFORM,
        &["Misty-arm.exe", "Misty-arm.msi"],
        "Misty-arm.exe",
    );
    assert_eq!(
        public_asset_names(&[x64, arm]).unwrap(),
        BTreeSet::from([
            "Misty-x64.exe".to_owned(),
            "Misty-x64.msi".to_owned(),
            "Misty-arm.exe".to_owned(),
            "Misty-arm.msi".to_owned(),
            "latest.json".to_owned()
        ])
    );
    let missing_msi = platform(WINDOWS_PLATFORM, &["Misty-x64.exe"], "Misty-x64.exe");
    assert!(public_asset_names(&[missing_msi])
        .unwrap_err()
        .to_string()
        .contains("exactly one .msi installer, found 0"));
    let unrecorded = platform(MACOS_PLATFORM, &["Misty.dmg"], "Misty.app.tar.gz");
    assert!(public_asset_names(&[unrecorded])
        .unwrap_err()
        .to_string()
        .contains("does not record updater asset"));
    let two = platform(
        MACOS_PLATFORM,
        &["Misty.app.tar.gz", "a.dmg", "b.dmg"],
        "Misty.app.tar.gz",
    );
    assert!(public_asset_names(&[two])
        .unwrap_err()
        .to_string()
        .contains("exactly one .dmg installer, found 2"));
    for unsupported in ["freebsd-x86_64", "linux-riscv64"] {
        let unknown = platform(unsupported, &["Misty"], "Misty");
        assert!(public_asset_names(&[unknown])
            .unwrap_err()
            .to_string()
            .contains("cannot select a public installer"));
    }
}

#[test]
fn a_public_release_must_serve_the_verified_latest_json() {
    let directory = tempfile::tempdir().unwrap();
    let updater = "Misty.exe";
    let msi = "Misty.msi";
    fs::write(directory.path().join(updater), "installer").unwrap();
    fs::write(directory.path().join(msi), "msi").unwrap();
    fs::write(
        directory.path().join("latest.json"),
        r#"{"version":"0.1.0"}"#,
    )
    .unwrap();
    let mut manifest = platform(WINDOWS_PLATFORM, &[updater, msi], updater);
    manifest.files[0].sha256 = artifacts::sha256(&directory.path().join(updater)).unwrap();
    manifest.files[0].bytes = 9;
    manifest.files[1].sha256 = artifacts::sha256(&directory.path().join(msi)).unwrap();
    manifest.files[1].bytes = 3;
    assert!(public_release(
        directory.path(),
        &[manifest],
        &json!({ "version": "0.2.0" })
    )
    .unwrap_err()
    .to_string()
    .contains("latest.json differs"));
}

#[test]
fn updater_metadata_refuses_unknown_platforms_and_missing_signatures() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("Misty.exe.sig"),
        "windows-signature\n",
    )
    .unwrap();
    let release = manifest("0.2.0", &[WINDOWS_PLATFORM]);
    let windows = platform(WINDOWS_PLATFORM, &[], "Misty.exe");
    let latest = latest_json(&release, std::slice::from_ref(&windows), directory.path()).unwrap();
    assert_eq!(
        latest["platforms"]["windows-x86_64"],
        json!({
            "signature": "windows-signature",
            "url": "https://github.com/misty-org/misty/releases/download/misty-v0.2.0/Misty.exe"
        })
    );
    assert_eq!(latest["version"], "0.2.0");
    for unsupported in ["freebsd-x86_64", "linux-riscv64"] {
        let mut unknown = windows.clone();
        unknown.platform = unsupported.to_owned();
        assert!(latest_json(&release, &[unknown], directory.path()).is_err());
    }
    assert!(latest_json(
        &release,
        &[platform(WINDOWS_PLATFORM, &[], "Missing.exe")],
        directory.path()
    )
    .is_err());
}

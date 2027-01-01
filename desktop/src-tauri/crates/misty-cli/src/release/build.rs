use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use walkdir::WalkDir;

use crate::{
    artifacts,
    process::{npm, CommandSpec},
    workspace::Workspace,
};

use super::{
    model::{
        cross_target, installer_extension, is_linux, is_macos, ReleaseManifest, LINUX_ARM_PLATFORM,
        LINUX_PLATFORM, MACOS_INTEL_PLATFORM, MACOS_PLATFORM, WINDOWS_ARM_PLATFORM,
        WINDOWS_PLATFORM,
    },
    state,
};

pub(super) fn platform(
    workspace: &Workspace,
    release: &ReleaseManifest,
    platform: &str,
    config_path: &Path,
) -> Result<()> {
    let output = tauri_build(workspace, platform, config_path)?;
    let bundle = output.join("bundle");
    if is_macos(platform) {
        pack_dmg(workspace, &bundle)?;
        notarize_macos_bundle(workspace, &bundle)?;
        verify_macos_bundle(workspace, &bundle, platform)?;
        archive_stapled_app(workspace, &bundle, platform)?;
    } else if cfg!(windows) && super::windows_signing::configured() {
        super::windows_signing::verify(workspace, &output)?;
    }
    let destination = state::release_root(workspace, &release.version).join(platform);
    if destination.exists() {
        std::fs::remove_dir_all(&destination)?;
    }
    std::fs::create_dir_all(&destination)?;
    let selected = select_artifacts(&bundle, platform)?;
    for path in &selected {
        std::fs::copy(
            path,
            destination.join(path.file_name().context("artifact has no file name")?),
        )?;
    }
    let (updater, signature) = updater_pair(&destination, platform)?;
    let manifest = super::model::PlatformManifest::from_files(
        release,
        platform,
        &destination,
        updater,
        signature,
    )?;
    manifest.write(&destination.join(format!("release-{platform}.json")))?;
    let checksums = artifacts::write_checksums(&destination)?;
    std::fs::rename(
        checksums,
        destination.join(format!("SHA256SUMS-{platform}")),
    )?;
    println!("Built {platform} artifacts in {}", destination.display());
    Ok(())
}

fn tauri_build(workspace: &Workspace, platform: &str, config_path: &Path) -> Result<PathBuf> {
    let bundles = if is_macos(platform) {
        "app,dmg"
    } else if is_linux(platform) {
        "appimage,deb,rpm"
    } else {
        "nsis,msi"
    };
    let mut arguments = vec!["run", "tauri", "--", "build", "--bundles", bundles];
    if let Some(target) = cross_target(platform) {
        arguments.extend(["--target", target]);
    }
    arguments.push("--config");
    let command = crate::zig::with_zig(CommandSpec::new(npm()))
        .args(arguments)
        .arg(config_path.as_os_str())
        .arg("--ci");
    let output = match cross_target(platform) {
        Some(target) => workspace
            .misty
            .join("desktop/src-tauri/target")
            .join(target),
        None => workspace.misty.join("desktop/src-tauri/target"),
    }
    .join("release");
    for leftover in WalkDir::new(output.join("bundle"))
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_file() && entry.file_name().to_string_lossy().starts_with("rw.")
        })
    {
        std::fs::remove_file(leftover.path())?;
    }
    command.run(&workspace.misty)?;
    Ok(output)
}

/// Packs the disk image with LZMA, about a quarter smaller than what Tauri makes. It is signed again because packing
/// makes a new file, and before notarizing because Apple's ticket belongs to the finished one.
fn pack_dmg(workspace: &Workspace, bundle: &Path) -> Result<()> {
    let dmg = find_extension(bundle, "dmg").context("macOS DMG was not produced")?;
    let name = dmg.file_name().context("DMG name missing")?;
    let packed = dmg.with_file_name(format!("rw.{}", name.to_string_lossy()));
    CommandSpec::new("hdiutil")
        .arg("convert")
        .arg(dmg.as_os_str())
        .args(["-ov", "-format", "ULMO", "-o"])
        .arg(packed.as_os_str())
        .run(&workspace.misty)?;
    std::fs::rename(&packed, &dmg)?;
    let identity = std::env::var("APPLE_SIGNING_IDENTITY")
        .context("APPLE_SIGNING_IDENTITY is required for a macOS release")?;
    CommandSpec::new("codesign")
        .args(["--force", "--timestamp", "--sign", &identity])
        .arg(dmg.as_os_str())
        .run(&workspace.misty)
}

fn archive_stapled_app(workspace: &Workspace, bundle: &Path, platform: &str) -> Result<()> {
    let app = find_app(bundle).context("macOS app bundle was not produced")?;
    let name = app
        .file_stem()
        .context("app name missing")?
        .to_string_lossy()
        .into_owned();
    let archive = app.with_file_name(format!("{name}_{}.app.tar.xz", mac_arch(platform)));
    // Misty repacks xz itself before Tauri's updater opens it (`installable` in the app's self_update.rs).
    CommandSpec::new("tar")
        .env("COPYFILE_DISABLE", "1")
        .arg("-cJf")
        .arg(archive.as_os_str())
        .args(["--options", "xz:compression-level=9,xz:threads=4"])
        .arg("-C")
        .arg(app.parent().context("app parent missing")?.as_os_str())
        .arg(app.file_name().context("app name missing")?)
        .run(&workspace.misty)?;
    sign_updater(workspace, &archive)
}

fn sign_updater(workspace: &Workspace, artifact: &Path) -> Result<()> {
    let configured_key = std::env::var("TAURI_SIGNING_PRIVATE_KEY")?;
    let key = if Path::new(&configured_key).is_file() {
        std::fs::read_to_string(&configured_key)?
    } else {
        configured_key
    };
    let password = std::env::var("TAURI_SIGNING_PRIVATE_KEY_PASSWORD").unwrap_or_default();
    CommandSpec::new(npm())
        .args([
            "run",
            "tauri",
            "--",
            "signer",
            "sign",
            "--password",
            &password,
        ])
        .arg(artifact.as_os_str())
        .env("TAURI_SIGNING_PRIVATE_KEY", key)
        .env_remove("TAURI_SIGNING_PRIVATE_KEY_PATH")
        .run(&workspace.misty)
}

fn notarize_macos_bundle(workspace: &Workspace, bundle: &Path) -> Result<()> {
    let profile = std::env::var("MISTY_NOTARY_KEYCHAIN_PROFILE")
        .unwrap_or_default()
        .trim()
        .to_owned();
    if profile.is_empty() {
        bail!("MISTY_NOTARY_KEYCHAIN_PROFILE is required for a macOS release");
    }
    let app = find_app(bundle).context("macOS app bundle was not produced")?;
    let dmg = find_extension(bundle, "dmg").context("macOS DMG was not produced")?;
    CommandSpec::new("xcrun")
        .args(["notarytool", "submit"])
        .arg(dmg.as_os_str())
        .args(["--keychain-profile", &profile, "--wait"])
        .run(&workspace.misty)?;
    for path in [&app, &dmg] {
        CommandSpec::new("xcrun")
            .args(["stapler", "staple"])
            .arg(path.as_os_str())
            .run(&workspace.misty)?;
    }
    Ok(())
}

fn mac_arch(platform: &str) -> &'static str {
    if platform == MACOS_INTEL_PLATFORM {
        "x86_64"
    } else {
        "arm64"
    }
}

fn verify_macos_bundle(workspace: &Workspace, bundle: &Path, platform: &str) -> Result<()> {
    let app = WalkDir::new(bundle)
        .into_iter()
        .filter_map(Result::ok)
        .find(|entry| {
            entry.file_type().is_dir() && entry.path().extension().is_some_and(|e| e == "app")
        })
        .map(|entry| entry.into_path())
        .context("macOS app bundle was not produced")?;
    let executable = std::fs::read_dir(app.join("Contents/MacOS"))?
        .filter_map(Result::ok)
        .find(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .context("macOS app bundle has no executable")?;
    let architectures = CommandSpec::new("lipo")
        .args(["-archs"])
        .arg(executable.as_os_str())
        .capture(&workspace.misty)?;
    let expected = mac_arch(platform);
    if architectures.split_whitespace().collect::<Vec<_>>() != [expected] {
        bail!(
            "{platform} release binary is {} rather than {expected}",
            architectures.trim()
        );
    }
    CommandSpec::new("codesign")
        .args(["--verify", "--deep", "--strict", "--verbose=2"])
        .arg(app.as_os_str())
        .run(&workspace.misty)?;
    CommandSpec::new("spctl")
        .args(["--assess", "--type", "execute", "--verbose=4"])
        .arg(app.as_os_str())
        .run(&workspace.misty)?;
    if let Some(dmg) = find_extension(bundle, "dmg") {
        CommandSpec::new("xcrun")
            .args(["stapler", "validate"])
            .arg(dmg.as_os_str())
            .run(&workspace.misty)?;
    }
    Ok(())
}

fn select_artifacts(bundle: &Path, platform: &str) -> Result<Vec<PathBuf>> {
    let extensions: &[&str] = if is_macos(platform) {
        &["dmg", "xz", "sig"]
    } else if is_linux(platform) {
        &["AppImage", "deb", "rpm", "sig"]
    } else {
        &["exe", "msi", "sig"]
    };
    let stapled = format!("_{}.app.tar.xz", mac_arch(platform));
    let files = artifacts::files_under(bundle)?
        .into_iter()
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extensions.contains(&extension))
        })
        .filter(|path| {
            let name = path.to_string_lossy();
            !is_macos(platform) || !name.contains(".app.tar.") || name.contains(&stapled)
        })
        .collect::<Vec<_>>();
    if files.is_empty() {
        bail!(
            "no {platform} release artifacts were found under {}",
            bundle.display()
        );
    }
    Ok(files)
}

fn updater_pair(root: &Path, platform: &str) -> Result<(String, String)> {
    let files = artifacts::files_under(root)?;
    let stapled = format!("_{}.app.tar.xz", mac_arch(platform));
    let updater = files
        .iter()
        .find(|path| is_macos(platform) && path.to_string_lossy().ends_with(&stapled))
        .or_else(|| {
            files.iter().find(|path| {
                if is_macos(platform) {
                    path.to_string_lossy().ends_with(".app.tar.xz")
                } else {
                    path.extension()
                        .is_some_and(|extension| extension == installer_extension(platform))
                }
            })
        })
        .context("updater artifact was not produced")?;
    let signature = files
        .iter()
        .find(|path| {
            path.file_name().is_some_and(|name| {
                name.to_string_lossy()
                    == format!("{}.sig", updater.file_name().unwrap().to_string_lossy())
            })
        })
        .context("updater signature was not produced")?;
    Ok((
        updater.file_name().unwrap().to_string_lossy().into_owned(),
        signature
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
    ))
}

pub(super) fn current_platforms() -> Result<&'static [&'static str]> {
    if cfg!(target_os = "macos") {
        Ok(&[MACOS_PLATFORM, MACOS_INTEL_PLATFORM])
    } else if cfg!(windows) {
        Ok(&[WINDOWS_PLATFORM, WINDOWS_ARM_PLATFORM])
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Ok(&[LINUX_PLATFORM])
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Ok(&[LINUX_ARM_PLATFORM])
    } else {
        bail!("desktop releases must be built on macOS, Windows or Linux")
    }
}

fn find_extension(root: &Path, extension: &str) -> Option<PathBuf> {
    WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .find(|entry| {
            entry.file_type().is_file()
                && !entry.file_name().to_string_lossy().starts_with("rw.")
                && entry
                    .path()
                    .extension()
                    .is_some_and(|value| value == extension)
        })
        .map(|entry| entry.into_path())
}

fn find_app(root: &Path) -> Option<PathBuf> {
    WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .find(|entry| {
            entry.file_type().is_dir()
                && entry.path().extension().is_some_and(|value| value == "app")
        })
        .map(|entry| entry.into_path())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::tests::{app, locked, manifest, release_env};

    fn touch(root: &Path, names: &[&str]) {
        for name in names {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, name).unwrap();
        }
    }

    #[test]
    fn each_platform_keeps_only_its_installers_and_signatures() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        touch(
            root,
            &[
                "dmg/Misty.dmg",
                "macos/Misty.app.tar.gz",
                "macos/Misty.app.tar.gz.sig",
                "macos/Misty_arm64.app.tar.xz",
                "macos/Misty_arm64.app.tar.xz.sig",
                "nsis/Misty-setup.exe",
                "nsis/Misty-setup.exe.sig",
                "notes.txt",
            ],
        );
        let names = |platform: &str| {
            select_artifacts(root, platform)
                .unwrap()
                .iter()
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(MACOS_PLATFORM),
            [
                "Misty.dmg",
                "Misty_arm64.app.tar.xz",
                "Misty_arm64.app.tar.xz.sig",
                "Misty-setup.exe.sig"
            ]
        );
        assert_eq!(names(WINDOWS_ARM_PLATFORM).len(), 4);
        let empty = tempfile::tempdir().unwrap();
        assert!(select_artifacts(empty.path(), MACOS_PLATFORM)
            .unwrap_err()
            .to_string()
            .contains("no macos-aarch64 release artifacts"));
    }

    #[test]
    fn the_updater_is_paired_with_its_signature() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        touch(
            root,
            &[
                "Misty.app.tar.xz",
                "Misty.app.tar.xz.sig",
                "Misty-setup.exe",
            ],
        );
        assert_eq!(
            updater_pair(root, MACOS_PLATFORM).unwrap(),
            ("Misty.app.tar.xz".into(), "Misty.app.tar.xz.sig".into())
        );
        touch(
            root,
            &["Misty_arm64.app.tar.xz", "Misty_arm64.app.tar.xz.sig"],
        );
        assert_eq!(
            updater_pair(root, MACOS_PLATFORM).unwrap(),
            (
                "Misty_arm64.app.tar.xz".into(),
                "Misty_arm64.app.tar.xz.sig".into()
            )
        );
        assert!(updater_pair(root, WINDOWS_PLATFORM)
            .unwrap_err()
            .to_string()
            .contains("signature was not produced"));
        let empty = tempfile::tempdir().unwrap();
        assert!(updater_pair(empty.path(), WINDOWS_PLATFORM)
            .unwrap_err()
            .to_string()
            .contains("updater artifact was not produced"));
    }

    #[test]
    fn bundles_are_found_by_their_kind() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        assert_eq!(find_app(root), None);
        assert_eq!(find_extension(root, "dmg"), None);
        touch(
            root,
            &[
                "macos/Misty.app/Contents/Info.plist",
                "dmg/Misty.dmg",
                "dmg/rw.1.Misty.dmg",
            ],
        );
        assert_eq!(find_app(root), Some(root.join("macos/Misty.app")));
        assert_eq!(
            find_extension(root, "dmg"),
            Some(root.join("dmg/Misty.dmg"))
        );
        assert_eq!(find_extension(root, "app"), None);
    }

    #[test]
    fn this_computer_builds_its_own_platforms() {
        if cfg!(target_os = "macos") {
            assert_eq!(
                current_platforms().unwrap(),
                [MACOS_PLATFORM, MACOS_INTEL_PLATFORM]
            );
        } else if cfg!(windows) {
            assert_eq!(
                current_platforms().unwrap(),
                [WINDOWS_PLATFORM, WINDOWS_ARM_PLATFORM]
            );
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            assert_eq!(current_platforms().unwrap(), [LINUX_PLATFORM]);
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            assert_eq!(current_platforms().unwrap(), [LINUX_ARM_PLATFORM]);
        } else {
            assert!(current_platforms().is_err());
        }
    }

    #[test]
    fn the_updater_is_signed_with_the_key_or_its_file() {
        let app = app("1.2.3");
        let artifact = app.fake.write("Misty.app.tar.gz", "updater");
        let key = app.fake.write("updater.key", "file-key");
        let _guard = locked();
        std::env::set_var("TAURI_SIGNING_PRIVATE_KEY", &key);
        sign_updater(&app.workspace, &artifact).unwrap();
        release_env();
        sign_updater(&app.workspace, &artifact).unwrap();
        assert_eq!(
            app.fake
                .calls()
                .iter()
                .filter(|call| call.starts_with("npm run tauri -- signer sign")
                    && call.ends_with("Misty.app.tar.gz"))
                .count(),
            2
        );
        std::env::remove_var("TAURI_SIGNING_PRIVATE_KEY");
        let result = sign_updater(&app.workspace, &artifact);
        release_env();
        assert!(result.is_err());
    }

    #[test]
    fn notarizing_needs_a_profile_an_app_and_a_dmg() {
        let app = app("1.2.3");
        let bundle = app.fake.path("bundle");
        let _guard = locked();
        std::env::set_var("MISTY_NOTARY_KEYCHAIN_PROFILE", " ");
        let error = notarize_macos_bundle(&app.workspace, &bundle).unwrap_err();
        release_env();
        assert!(error.to_string().contains("MISTY_NOTARY_KEYCHAIN_PROFILE"));
        assert!(notarize_macos_bundle(&app.workspace, &bundle)
            .unwrap_err()
            .to_string()
            .contains("app bundle was not produced"));
        touch(&bundle, &["macos/Misty.app/Contents/Info.plist"]);
        assert!(notarize_macos_bundle(&app.workspace, &bundle)
            .unwrap_err()
            .to_string()
            .contains("DMG was not produced"));
        assert!(app.fake.calls().is_empty());
    }

    #[test]
    fn a_mac_bundle_must_be_built_for_its_own_architecture() {
        let app = app("1.2.3");
        let bundle = app.fake.path("bundle");
        assert!(verify_macos_bundle(&app.workspace, &bundle, MACOS_PLATFORM).is_err());
        std::fs::create_dir_all(bundle.join("macos/Misty.app/Contents/MacOS")).unwrap();
        assert!(verify_macos_bundle(&app.workspace, &bundle, MACOS_PLATFORM)
            .unwrap_err()
            .to_string()
            .contains("no executable"));
        touch(&bundle, &["macos/Misty.app/Contents/MacOS/misty"]);
        app.fake.answer("lipo", "x86_64 arm64\n");
        assert!(verify_macos_bundle(&app.workspace, &bundle, MACOS_PLATFORM)
            .unwrap_err()
            .to_string()
            .contains("rather than arm64"));
        app.fake.answer("lipo", "arm64\n");
        assert!(
            verify_macos_bundle(&app.workspace, &bundle, MACOS_INTEL_PLATFORM)
                .unwrap_err()
                .to_string()
                .contains("rather than x86_64")
        );
        assert!(!app.fake.called("codesign"));
        verify_macos_bundle(&app.workspace, &bundle, MACOS_PLATFORM).unwrap();
        assert!(app.fake.called("spctl --assess --type execute"));
        assert!(!app.fake.called("xcrun stapler validate"));
        app.fake.answer("lipo", "x86_64\n");
        verify_macos_bundle(&app.workspace, &bundle, MACOS_INTEL_PLATFORM).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_failed_tauri_build_stops_the_platform() {
        let app = app("1.2.3");
        let release = manifest("1.2.3", &[MACOS_PLATFORM]);
        let config = app.fake.write("tauri.release.conf.json", "{}");
        app.fake.fail("npm-run", 1);
        assert!(platform(&app.workspace, &release, MACOS_PLATFORM, &config).is_err());
        assert!(app
            .fake
            .called("npm run tauri -- build --bundles app,dmg --target aarch64-apple-darwin"));
    }
}

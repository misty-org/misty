use super::*;
use model::MACOS_INTEL_PLATFORM;

use std::{
    path::{Path, PathBuf},
    sync::MutexGuard,
};

use base64::{engine::general_purpose::STANDARD, Engine};

use crate::test_support::{commit_all, env_lock, fake_tools, git_in, init_repo, Fake};

pub(super) const PUBLIC_KEY: &str = "untrusted comment: minisign public key E7620F1842B4E81F\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
pub(super) const SIGNATURE: &str = "untrusted comment: signature from minisign secret key\nRWQf6LRCGA9i59SLOFxz6NxvASXDJeRtuZykwQepbDEGt87ig1BNpWaVWuNrm73YiIiJbq71Wi+dP9eKL8OC351vwIasSSbXxwA=\ntrusted comment: timestamp:1555779966\tfile:test\nQtKMXWyYcwdpZAlPF7tE2ENJkRd1ujvKjlj1m9RtHTBnZPa5WKU5uWRs5GoP5M/VqE81QFuMKI5k/SfNQUaOAA==";
pub(super) const SIGNED: &str = "test";
pub(super) const IDENTITY: &str = "Developer ID Application: Misty (TEAM)";

pub(super) fn encoded(text: &str) -> String {
    STANDARD.encode(text)
}

pub(super) fn locked() -> MutexGuard<'static, ()> {
    fake_tools();
    env_lock()
}

pub(super) fn host_platform() -> &'static str {
    if cfg!(windows) {
        WINDOWS_PLATFORM
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        super::model::LINUX_PLATFORM
    } else if cfg!(target_os = "linux") {
        super::model::LINUX_ARM_PLATFORM
    } else {
        MACOS_PLATFORM
    }
}

pub(super) fn host_os() -> ReleaseOs {
    if cfg!(windows) {
        ReleaseOs::Windows
    } else if cfg!(target_os = "linux") {
        ReleaseOs::Linux
    } else {
        ReleaseOs::Macos
    }
}

pub(super) struct App {
    pub fake: Fake,
    pub workspace: Workspace,
    _origin: tempfile::TempDir,
}

impl App {
    pub fn head(&self) -> String {
        self.fake.git(&["rev-parse", "HEAD"]).trim().to_owned()
    }

    pub fn release_root(&self, version: &str) -> PathBuf {
        state::release_root(&self.workspace, version)
    }

    pub fn manifest(&self, version: &str, platforms: &[&str]) -> ReleaseManifest {
        let mut manifest = manifest(version, platforms);
        manifest.source_commit = self.head();
        manifest
    }

    pub fn save_manifest(&self, manifest: &ReleaseManifest) {
        let root = self.release_root(&manifest.version);
        fs::create_dir_all(&root).unwrap();
        manifest.write(&root.join(RELEASE_MANIFEST_NAME)).unwrap();
    }
}

pub(super) fn workspace_at(misty: &Path) -> Workspace {
    Workspace {
        root: misty.parent().unwrap().to_path_buf(),
        misty: misty.to_path_buf(),
        server: misty.join("server"),
        website: misty.join("website"),
        features: misty.join("desktop/src/features"),
        cli: misty.join("cli"),
        cloud: misty.join("cloud"),
    }
}

pub(super) fn app(version: &str) -> App {
    let fake = Fake::new();
    let workspace = workspace_at(&fake.root);
    fake.write("package.json", &format!("{{\"version\":\"{version}\"}}\n"));
    fake.write(
        "desktop/src-tauri/tauri.conf.json",
        &format!("{{\"version\":\"{version}\"}}\n"),
    );
    fake.write(
        "desktop/src-tauri/Cargo.toml",
        &format!("[package]\nname = \"misty\"\nversion = \"{version}\"\n"),
    );
    fake.write("cli/Cargo.toml", "[package]\n");
    fake.write(
        "package-lock.json",
        r#"{"packages":{"node_modules/@tauri-apps/cli":{"version":"2.5.0"}}}"#,
    );
    init_repo(&fake.root);
    fake.git(&["config", "tag.gpgsign", "false"]);
    fs::write(
        fake.root.join(".git/info/exclude"),
        ".fake/\nartifacts/\ndesktop/src-tauri/target/\ndist/\n*.cdx.json\n",
    )
    .unwrap();
    commit_all(&fake.root, "app");
    let origin = tempfile::tempdir().unwrap();
    git_in(origin.path(), &["init", "-q", "--bare", "-b", "main"]);
    fake.git(&[
        "remote",
        "add",
        "origin",
        origin.path().to_string_lossy().as_ref(),
    ]);
    fake.git(&["push", "-q", "origin", "main"]);
    fake.git(&["fetch", "-q", "origin"]);
    App {
        fake,
        workspace,
        _origin: origin,
    }
}

pub(super) fn manifest(version: &str, platforms: &[&str]) -> ReleaseManifest {
    ReleaseManifest {
        version: version.to_owned(),
        tag: format!("misty-v{version}"),
        source_commit: "source".to_owned(),
        cli_version: "0.1.0".to_owned(),
        config_sha256: "config".to_owned(),
        created_at: Utc::now(),
        platforms: platforms.iter().map(|item| (*item).to_owned()).collect(),
        build_environment: Default::default(),
    }
}

pub(super) fn release_env() {
    std::env::set_var("MISTY_RELEASE_WEB_URL", "https://mistysys.com");
    std::env::set_var("TAURI_SIGNING_PUBLIC_KEY", encoded(PUBLIC_KEY));
    std::env::set_var("TAURI_SIGNING_PRIVATE_KEY", "inline-signing-key");
    std::env::set_var("APPLE_SIGNING_IDENTITY", IDENTITY);
    std::env::set_var("MISTY_NOTARY_KEYCHAIN_PROFILE", "misty-notary");
    for name in ["WINDOWS_CERTIFICATE_THUMBPRINT", "WINDOWS_TIMESTAMP_URL"] {
        std::env::remove_var(name);
    }
}

pub(super) fn ready_tools(fake: &Fake) {
    fake.answer(
        "rustup-target-list",
        "aarch64-apple-darwin\nx86_64-apple-darwin\nx86_64-pc-windows-msvc\naarch64-pc-windows-msvc\nx86_64-unknown-linux-gnu\naarch64-unknown-linux-gnu\n",
    );
    fake.answer(
        "security-find-identity",
        &format!("  1) ABCDEF \"{IDENTITY}\"\n     1 valid identities found\n"),
    );
}

pub(super) fn signed_platform(
    root: &Path,
    release: &ReleaseManifest,
    platform: &str,
    updater: &str,
    installer: &str,
) -> super::model::PlatformManifest {
    fs::create_dir_all(root).unwrap();
    fs::write(root.join(updater), SIGNED).unwrap();
    fs::write(root.join(format!("{updater}.sig")), encoded(SIGNATURE)).unwrap();
    if installer != updater {
        fs::write(root.join(installer), "installer").unwrap();
    }
    let manifest = PlatformManifest::from_files(
        release,
        platform,
        root,
        updater.to_owned(),
        format!("{updater}.sig"),
    )
    .unwrap();
    manifest
        .write(&root.join(format!("release-{platform}.json")))
        .unwrap();
    manifest
}

#[test]
fn platform_selection_defaults_to_host() {
    let selected = selected_platforms(&[]);
    if cfg!(target_os = "macos") {
        assert_eq!(selected.unwrap(), [MACOS_PLATFORM, MACOS_INTEL_PLATFORM]);
    } else if cfg!(windows) {
        assert_eq!(selected.unwrap(), [WINDOWS_PLATFORM, WINDOWS_ARM_PLATFORM]);
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(selected.unwrap(), [model::LINUX_PLATFORM]);
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        assert_eq!(selected.unwrap(), [model::LINUX_ARM_PLATFORM]);
    } else {
        assert!(selected.is_err());
    }
}

#[test]
fn platform_selection_accepts_explicit_platforms_without_duplicates() {
    assert_eq!(
        selected_platforms(&[ReleaseOs::Macos]).unwrap(),
        [MACOS_PLATFORM, MACOS_INTEL_PLATFORM]
    );
    assert_eq!(
        selected_platforms(&[ReleaseOs::Windows]).unwrap(),
        [WINDOWS_PLATFORM, WINDOWS_ARM_PLATFORM]
    );
    assert_eq!(
        selected_platforms(&[ReleaseOs::Linux]).unwrap(),
        [model::LINUX_PLATFORM, model::LINUX_ARM_PLATFORM]
    );
    assert_eq!(
        selected_platforms(&[ReleaseOs::Windows, ReleaseOs::Macos, ReleaseOs::Windows]).unwrap(),
        [
            MACOS_PLATFORM,
            MACOS_INTEL_PLATFORM,
            WINDOWS_PLATFORM,
            WINDOWS_ARM_PLATFORM
        ]
    );
}

#[test]
fn a_test_build_keeps_the_release_policy_without_signing() {
    let build = config::test_build();
    assert_eq!(build["app"]["security"]["csp"], config::csp());
    assert_eq!(build["bundle"]["createUpdaterArtifacts"], false);
    assert!(build["bundle"].get("windows").is_none());
}

#[test]
fn no_release_ships_node() {
    let _guard = locked();
    std::env::set_var("TAURI_SIGNING_PUBLIC_KEY", format!("RW{}", "a".repeat(54)));
    std::env::remove_var("WINDOWS_CERTIFICATE_THUMBPRINT");
    for build in [config::test_build(), config::build().unwrap()] {
        assert!(build["bundle"].get("externalBin").is_none());
        assert!(build["bundle"].get("resources").is_none());
    }
}

#[test]
fn the_app_version_comes_from_package_json() {
    let app = app("1.2.3");
    assert_eq!(app_version(&app.workspace).unwrap(), "1.2.3");
    app.fake.write("package.json", "{}");
    assert!(app_version(&app.workspace)
        .unwrap_err()
        .to_string()
        .contains("no version"));
}

#[test]
fn local_platforms_keep_only_what_this_machine_builds() {
    let release = manifest("1.2.3", &[host_platform(), "freebsd-x86_64"]);
    assert_eq!(local_platforms(&release).unwrap(), [host_platform()]);
    let release = manifest("1.2.3", &["freebsd-x86_64"]);
    assert!(local_platforms(&release)
        .unwrap_err()
        .to_string()
        .contains("no platform this machine builds"));
}

#[test]
fn a_start_with_another_version_stops_before_any_check() {
    let app = app("1.2.3");
    let error = start(&app.workspace, "1.2.4", true, &[host_os()]).unwrap_err();
    assert!(error.to_string().contains("does not match"));
    assert!(app.fake.calls().is_empty());
    assert!(start(&app.workspace, "nonsense", true, &[host_os()]).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn a_dry_run_start_writes_the_manifest_and_tags_nothing() {
    let app = app("1.2.3");
    ready_tools(&app.fake);
    let _guard = locked();
    release_env();
    start(&app.workspace, "v1.2.3", true, &[host_os()]).unwrap();
    assert!(check(&app.workspace).is_ok());
    let root = app.release_root("1.2.3");
    let manifest = ReleaseManifest::read(&root.join(RELEASE_MANIFEST_NAME)).unwrap();
    assert_eq!(manifest.tag, "misty-v1.2.3");
    assert_eq!(manifest.source_commit, app.head());
    if cfg!(windows) {
        assert_eq!(manifest.platforms, [host_platform()]);
    } else {
        assert_eq!(manifest.platforms, [MACOS_PLATFORM, MACOS_INTEL_PLATFORM]);
    }
    assert_eq!(
        manifest.config_sha256,
        artifacts::sha256(&root.join("tauri.release.conf.json")).unwrap()
    );
    assert_eq!(
        manifest.build_environment["MISTY_PUBLIC_URL"],
        "https://mistysys.com"
    );
    assert!(!root.join(CHECKED_COMMIT_NAME).exists());
    assert!(app.fake.called("gh auth status"));
    assert!(!app.fake.called("gh release"));
    assert!(app.fake.git(&["tag"]).trim().is_empty());

    build(&app.workspace, "1.2.3", true).unwrap();
    assert!(!app.fake.called("npm ci"));

    std::env::set_var("MISTY_RELEASE_WEB_URL", "https://example.com");
    assert!(build(&app.workspace, "1.2.3", true)
        .unwrap_err()
        .to_string()
        .contains("website configuration differs"));
    std::env::set_var("MISTY_RELEASE_WEB_URL", "https://mistysys.com");
    std::env::set_var("WINDOWS_CERTIFICATE_THUMBPRINT", "a".repeat(40));
    std::env::set_var("WINDOWS_TIMESTAMP_URL", "https://timestamp.example.com");
    let result = build(&app.workspace, "1.2.3", true);
    release_env();
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("release configuration differs"));
}

#[cfg(target_os = "macos")]
#[test]
fn a_build_runs_the_checks_when_release_start_did_not() {
    let app = app("1.2.3");
    ready_tools(&app.fake);
    app.fake.fail("npm-run-check", 1);
    let _guard = locked();
    release_env();
    start(&app.workspace, "1.2.3", true, &[host_os()]).unwrap();
    assert!(build(&app.workspace, "1.2.3", false).is_err());
    assert!(app.fake.called("npm ci"));
    assert!(app.fake.called("npm run check"));
    assert!(!app.fake.called("npm run build"));
}

#[cfg(target_os = "macos")]
#[test]
fn a_macos_build_notarizes_signs_and_records_its_artifacts() {
    let app = app("1.2.3");
    ready_tools(&app.fake);
    app.fake.answer("lipo", "arm64\n");
    let _guard = locked();
    release_env();
    start(&app.workspace, "1.2.3", true, &[ReleaseOs::Macos]).unwrap();
    let root = app.release_root("1.2.3");
    let started = root.join(RELEASE_MANIFEST_NAME);
    let mut apple_silicon = ReleaseManifest::read(&started).unwrap();
    assert_eq!(
        apple_silicon.platforms,
        [MACOS_PLATFORM, MACOS_INTEL_PLATFORM]
    );
    apple_silicon.platforms = vec![MACOS_PLATFORM.into()];
    apple_silicon.write(&started).unwrap();
    fs::write(root.join(CHECKED_COMMIT_NAME), app.head()).unwrap();
    app.fake.write("dist/assets/index.js", "console.log(1)");
    app.fake.write(
        "artifacts/release/1.2.3/shared/misty-web.cdx.json",
        r#"{"components":[{"name":"react","version":"18.0.0","purl":"pkg:npm/react@18.0.0","licenses":[{"license":{"id":"MIT"}}]}]}"#,
    );
    app.fake.write("desktop/src-tauri/misty.cdx.json", "{}");
    let bundle = "desktop/src-tauri/target/aarch64-apple-darwin/release/bundle";
    app.fake.write(
        &format!("{bundle}/macos/Misty.app/Contents/MacOS/misty"),
        "binary",
    );
    app.fake
        .write(&format!("{bundle}/dmg/Misty_1.2.3_aarch64.dmg"), "dmg");
    app.fake.write(
        &format!("{bundle}/macos/Misty_arm64.app.tar.xz.sig"),
        "signature",
    );

    build(&app.workspace, "1.2.3", false).unwrap();

    let platform_root = root.join(MACOS_PLATFORM);
    let platform =
        PlatformManifest::read(&platform_root.join("release-macos-aarch64.json")).unwrap();
    assert_eq!(platform.updater_asset, "Misty_arm64.app.tar.xz");
    assert_eq!(platform.signature_asset, "Misty_arm64.app.tar.xz.sig");
    assert_eq!(
        platform
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect::<Vec<_>>(),
        [
            "Misty_1.2.3_aarch64.dmg",
            "Misty_arm64.app.tar.xz",
            "Misty_arm64.app.tar.xz.sig"
        ]
    );
    assert!(platform_root.join("SHA256SUMS-macos-aarch64").is_file());
    for name in [
        "bundle-size.json",
        "misty-rust.cdx.json",
        "THIRD_PARTY_NOTICES.md",
    ] {
        assert!(root.join("shared").join(name).is_file(), "{name}");
    }
    assert!(!app.fake.path("desktop/src-tauri/misty.cdx.json").exists());
    assert!(!app.fake.called("npm run check"));
    for call in [
        "npm ci",
        "npm run build",
        "npm run tauri -- build --bundles app,dmg --target aarch64-apple-darwin --config",
        "hdiutil convert",
        "codesign --force --timestamp --sign",
        "xcrun notarytool submit",
        "xcrun stapler staple",
        "lipo -archs",
        "codesign --verify --deep --strict",
        "spctl --assess",
        "xcrun stapler validate",
        "npm run tauri -- signer sign",
    ] {
        assert!(app.fake.called(call), "{call}");
    }
}

#[test]
fn an_upload_sends_every_verified_platform_file_to_the_draft() {
    let app = app("1.2.3");
    let release = app.manifest("1.2.3", &[host_platform()]);
    app.save_manifest(&release);
    let root = app.release_root("1.2.3");
    let _guard = locked();
    release_env();
    assert!(upload(&app.workspace, "1.2.3", true)
        .unwrap_err()
        .to_string()
        .contains("before uploading"));
    signed_platform(
        &root.join(host_platform()),
        &release,
        host_platform(),
        "Misty.app.tar.gz",
        "Misty.dmg",
    );
    fs::create_dir_all(root.join("shared")).unwrap();
    fs::write(root.join("shared/bundle-size.json"), "{}").unwrap();
    upload(&app.workspace, "1.2.3", true).unwrap();
    assert!(!app.fake.called("gh"));

    app.fake.answer("gh-release-view", r#"{"isDraft":true}"#);
    upload(&app.workspace, "1.2.3", false).unwrap();
    let calls = app.fake.calls();
    let sent = calls
        .iter()
        .find(|call| call.starts_with("gh release upload misty-v1.2.3"))
        .unwrap();
    assert!(sent.contains("--clobber"));
    assert!(sent.contains("Misty.dmg"));
    assert!(sent.contains("bundle-size.json"));
}

#[test]
fn an_upload_refuses_a_platform_built_from_another_release() {
    let app = app("1.2.3");
    let release = app.manifest("1.2.3", &[host_platform()]);
    app.save_manifest(&release);
    let mut other = release.clone();
    other.source_commit = "other".to_owned();
    signed_platform(
        &app.release_root("1.2.3").join(host_platform()),
        &other,
        host_platform(),
        "Misty.app.tar.gz",
        "Misty.dmg",
    );
    let _guard = locked();
    release_env();
    assert!(upload(&app.workspace, "1.2.3", true)
        .unwrap_err()
        .to_string()
        .contains("does not match the release"));
}

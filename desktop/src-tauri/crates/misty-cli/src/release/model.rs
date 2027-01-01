use std::{fs, path::Path};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::artifacts;

pub const PUBLIC_REPOSITORY: &str = "misty-org/misty";
pub fn updater_endpoint() -> String {
    format!("https://github.com/{PUBLIC_REPOSITORY}/releases/latest/download/latest.json")
}

pub const RELEASE_MANIFEST_NAME: &str = "misty-release-manifest.json";
pub const MACOS_PLATFORM: &str = "macos-aarch64";
pub const MACOS_INTEL_PLATFORM: &str = "macos-x86_64";

pub fn is_macos(platform: &str) -> bool {
    matches!(platform, MACOS_PLATFORM | MACOS_INTEL_PLATFORM)
}
pub const WINDOWS_PLATFORM: &str = "windows-x86_64";
pub const WINDOWS_ARM_PLATFORM: &str = "windows-aarch64";
/// Linux builds natively for the host architecture.
pub const LINUX_PLATFORM: &str = "linux-x86_64";
pub const LINUX_ARM_PLATFORM: &str = "linux-aarch64";

pub fn is_linux(platform: &str) -> bool {
    matches!(platform, LINUX_PLATFORM | LINUX_ARM_PLATFORM)
}

/// The extension of the one file people download, which is also the update on Windows and Linux.
pub fn installer_extension(platform: &str) -> &'static str {
    if is_macos(platform) {
        "dmg"
    } else if is_linux(platform) {
        "AppImage"
    } else {
        "exe"
    }
}

pub fn cross_target(platform: &str) -> Option<&'static str> {
    match platform {
        MACOS_PLATFORM => Some("aarch64-apple-darwin"),
        MACOS_INTEL_PLATFORM => Some("x86_64-apple-darwin"),
        WINDOWS_ARM_PLATFORM => Some("aarch64-pc-windows-msvc"),
        _ => None,
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ReleaseManifest {
    pub version: String,
    pub tag: String,
    pub source_commit: String,
    pub cli_version: String,
    pub config_sha256: String,
    pub created_at: DateTime<Utc>,
    pub platforms: Vec<String>,
    #[serde(default)]
    pub build_environment: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PlatformManifest {
    pub version: String,
    pub tag: String,
    pub platform: String,
    pub source_commit: String,
    pub updater_asset: String,
    pub signature_asset: String,
    pub files: Vec<ArtifactRecord>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ArtifactRecord {
    pub name: String,
    pub sha256: String,
    pub bytes: u64,
}

impl PlatformManifest {
    pub fn from_files(
        release: &ReleaseManifest,
        platform: &str,
        root: &Path,
        updater_asset: String,
        signature_asset: String,
    ) -> Result<Self> {
        let mut files = Vec::new();
        for path in artifacts::files_under(root)? {
            let name = path
                .file_name()
                .context("release artifact has no file name")?
                .to_string_lossy()
                .into_owned();
            files.push(ArtifactRecord {
                name,
                sha256: artifacts::sha256(&path)?,
                bytes: fs::metadata(&path)?.len(),
            });
        }
        files.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(Self {
            version: release.version.clone(),
            tag: release.tag.clone(),
            platform: platform.to_owned(),
            source_commit: release.source_commit.clone(),
            updater_asset,
            signature_asset,
            files,
        })
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        fs::write(path, format!("{}\n", serde_json::to_string_pretty(self)?))
            .with_context(|| format!("could not write {}", path.display()))
    }

    pub fn read(path: &Path) -> Result<Self> {
        let contents = fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        serde_json::from_str(&contents)
            .with_context(|| format!("could not parse {}", path.display()))
    }
}

impl ReleaseManifest {
    pub fn write(&self, path: &Path) -> Result<()> {
        fs::write(path, format!("{}\n", serde_json::to_string_pretty(self)?))
            .with_context(|| format!("could not write {}", path.display()))
    }

    pub fn read(path: &Path) -> Result<Self> {
        let contents = fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        serde_json::from_str(&contents)
            .with_context(|| format!("could not parse {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_platform_builds_for_its_own_target() {
        assert_eq!(cross_target(MACOS_PLATFORM), Some("aarch64-apple-darwin"));
        assert_eq!(
            cross_target(MACOS_INTEL_PLATFORM),
            Some("x86_64-apple-darwin")
        );
        assert_eq!(
            cross_target(WINDOWS_ARM_PLATFORM),
            Some("aarch64-pc-windows-msvc")
        );
        assert_eq!(cross_target(WINDOWS_PLATFORM), None);
        assert_eq!(
            updater_endpoint(),
            "https://github.com/misty-org/misty/releases/latest/download/latest.json"
        );
    }

    #[test]
    fn manifests_record_their_files_and_read_back() {
        let directory = tempfile::tempdir().unwrap();
        let files = directory.path().join("files");
        fs::create_dir_all(files.join("nested")).unwrap();
        fs::write(files.join("b.exe"), "bb").unwrap();
        fs::write(files.join("nested/a.sig"), "a").unwrap();
        let release = ReleaseManifest {
            version: "1.0.0".to_owned(),
            tag: "misty-v1.0.0".to_owned(),
            source_commit: "commit".to_owned(),
            cli_version: "0.1.0".to_owned(),
            config_sha256: "config".to_owned(),
            created_at: Utc::now(),
            platforms: vec![WINDOWS_PLATFORM.to_owned()],
            build_environment: Default::default(),
        };
        let platform = PlatformManifest::from_files(
            &release,
            WINDOWS_PLATFORM,
            &files,
            "b.exe".to_owned(),
            "b.exe.sig".to_owned(),
        )
        .unwrap();
        assert_eq!(
            platform
                .files
                .iter()
                .map(|file| (file.name.as_str(), file.bytes))
                .collect::<Vec<_>>(),
            [("a.sig", 1), ("b.exe", 2)]
        );
        assert_eq!(platform.source_commit, "commit");
        let path = directory.path().join("platform.json");
        platform.write(&path).unwrap();
        assert_eq!(PlatformManifest::read(&path).unwrap().files.len(), 2);
        let path = directory.path().join("release.json");
        release.write(&path).unwrap();
        assert_eq!(ReleaseManifest::read(&path).unwrap().tag, "misty-v1.0.0");

        fs::write(&path, "{").unwrap();
        assert!(ReleaseManifest::read(&path)
            .unwrap_err()
            .to_string()
            .contains("could not parse"));
        assert!(PlatformManifest::read(&path).is_err());
        let missing = directory.path().join("missing.json");
        assert!(ReleaseManifest::read(&missing)
            .unwrap_err()
            .to_string()
            .contains("could not read"));
        assert!(PlatformManifest::read(&missing).is_err());
        assert!(release.write(&missing.join("x/y.json")).is_err());
        assert!(platform.write(&missing.join("x/y.json")).is_err());
    }
}

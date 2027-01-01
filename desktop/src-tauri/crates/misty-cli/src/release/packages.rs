use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use super::model::{
    ArtifactRecord, PlatformManifest, ReleaseManifest, LINUX_ARM_PLATFORM, LINUX_PLATFORM,
    MACOS_INTEL_PLATFORM, MACOS_PLATFORM, PUBLIC_REPOSITORY, WINDOWS_ARM_PLATFORM,
    WINDOWS_PLATFORM,
};

const HOMEPAGE: &str = "https://mistysys.com";

fn find_asset<'a>(
    manifests: &'a [PlatformManifest],
    platform: &str,
    predicate: impl Fn(&str) -> bool,
) -> Option<&'a ArtifactRecord> {
    manifests
        .iter()
        .find(|m| m.platform == platform)
        .and_then(|m| m.files.iter().find(|f| predicate(&f.name)))
}

fn ruby_version_template(value: &str, version: &str) -> String {
    if version.is_empty() {
        value.to_owned()
    } else {
        value.replace(version, "#{version}")
    }
}

fn scoop_version_template(value: &str, version: &str) -> String {
    if version.is_empty() {
        value.to_owned()
    } else {
        value.replace(version, "$version")
    }
}

fn formula_asset_block(
    manifests: &[PlatformManifest],
    platform: &str,
    default_name: &str,
    tag_ruby: &str,
) -> String {
    let asset = find_asset(manifests, platform, |name| {
        name.starts_with("misty-agents-") && !name.ends_with(".sig")
    });
    let name = asset.map(|f| f.name.as_str()).unwrap_or(default_name);
    let url = format!("https://github.com/{PUBLIC_REPOSITORY}/releases/download/{tag_ruby}/{name}");
    match asset.filter(|f| !f.sha256.is_empty()) {
        Some(record) => format!("      url \"{url}\"\n      sha256 \"{}\"", record.sha256),
        None => format!("      url \"{url}\""),
    }
}

/// Regenerates Homebrew Cask, Homebrew Formula, Scoop manifest, and npm CLI package metadata
/// under `misty/packaging/` using the verified release version and artifact SHA-256 hashes.
pub fn write_package_manifests(
    misty_root: &Path,
    release: &ReleaseManifest,
    manifests: &[PlatformManifest],
) -> Result<()> {
    let packaging = misty_root.join("packaging");
    let version = &release.version;
    let tag = &release.tag;
    let tag_ruby = ruby_version_template(tag, version);
    let tag_scoop = scoop_version_template(tag, version);

    let default_arm_dmg = format!("Misty_{version}_aarch64.dmg");
    let default_x64_dmg = format!("Misty_{version}_x64.dmg");
    let mac_arm_dmg = find_asset(manifests, MACOS_PLATFORM, |name| name.ends_with(".dmg"));
    let mac_x64_dmg = find_asset(manifests, MACOS_INTEL_PLATFORM, |name| {
        name.ends_with(".dmg")
    });
    let mac_arm_name = mac_arm_dmg
        .map(|f| f.name.as_str())
        .unwrap_or(&default_arm_dmg);
    let mac_x64_name = mac_x64_dmg
        .map(|f| f.name.as_str())
        .unwrap_or(&default_x64_dmg);
    let mac_arm_sha = mac_arm_dmg.map(|f| f.sha256.as_str()).unwrap_or("");
    let mac_x64_sha = mac_x64_dmg.map(|f| f.sha256.as_str()).unwrap_or("");

    let cask_dir = packaging.join("homebrew/Casks");
    fs::create_dir_all(&cask_dir)?;
    let arm_line = if mac_arm_sha.is_empty() {
        ":no_check".to_owned()
    } else {
        format!("\"{mac_arm_sha}\"")
    };
    let intel_line = if mac_x64_sha.is_empty() {
        ":no_check".to_owned()
    } else {
        format!("\"{mac_x64_sha}\"")
    };
    let (arch_line, cask_url) = if mac_arm_name == default_arm_dmg
        && mac_x64_name == default_x64_dmg
    {
        (
            r#"arch arm: "aarch64", intel: "x64""#.to_owned(),
            format!(
                "https://github.com/{PUBLIC_REPOSITORY}/releases/download/{tag_ruby}/Misty_#{{version}}_#{{arch}}.dmg"
            ),
        )
    } else {
        (
            format!("arch arm: \"{mac_arm_name}\", intel: \"{mac_x64_name}\""),
            format!(
                "https://github.com/{PUBLIC_REPOSITORY}/releases/download/{tag_ruby}/#{{arch}}"
            ),
        )
    };
    let cask = format!(
        r#"cask "misty" do
  {arch_line}

  version "{version}"
  sha256 arm:   {arm_line},
         intel: {intel_line}

  url "{cask_url}"
  name "Misty"
  desc "Build together with AI agents, Bots, and live Spaces"
  homepage "{HOMEPAGE}"

  livecheck do
    url :url
    strategy :github_latest
    regex(/^misty-v?(\d+(?:\.\d+)+(?:-[0-9A-Za-z.-]+)?)$/i)
  end

  depends_on macos: ">= :sonoma"

  app "Misty.app"

  zap trash: [
    "~/Library/Application Support/com.mistysys.desktop",
    "~/Library/Caches/com.mistysys.desktop",
    "~/Library/Preferences/com.mistysys.desktop.plist",
  ]
end
"#
    );
    fs::write(cask_dir.join("misty.rb"), cask).context("could not write Homebrew cask")?;

    let formula_dir = packaging.join("homebrew/Formula");
    fs::create_dir_all(&formula_dir)?;
    let mac_arm_host = formula_asset_block(
        manifests,
        MACOS_PLATFORM,
        "misty-agents-macos-aarch64",
        &tag_ruby,
    );
    let mac_x64_host = formula_asset_block(
        manifests,
        MACOS_INTEL_PLATFORM,
        "misty-agents-macos-x86_64",
        &tag_ruby,
    );
    let linux_arm_host = formula_asset_block(
        manifests,
        LINUX_ARM_PLATFORM,
        "misty-agents-linux-aarch64",
        &tag_ruby,
    );
    let linux_x64_host = formula_asset_block(
        manifests,
        LINUX_PLATFORM,
        "misty-agents-linux-x86_64",
        &tag_ruby,
    );
    let formula = format!(
        r##"class MistyHost < Formula
  desc "Misty headless host & CLI for agents, worktrees, and paired devices"
  homepage "{HOMEPAGE}"
  version "{version}"
  license "Proprietary"

  on_macos do
    if Hardware::CPU.arm?
{mac_arm_host}
    else
{mac_x64_host}
    end
  end

  on_linux do
    if Hardware::CPU.arm?
{linux_arm_host}
    else
{linux_x64_host}
    end
  end

  def install
    binary = Dir["misty-agents*"].find {{ |path| File.file?(path) }} || "misty-agents"
    bin.install binary => "misty-agents"
    bin.install_symlink bin/"misty-agents" => "misty"
  end

  test do
    assert_match "misty-agents", shell_output("#{{bin}}/misty-agents --help 2>&1", 2)
  end
end
"##
    );
    fs::write(formula_dir.join("misty-host.rb"), formula)
        .context("could not write Homebrew formula")?;

    let default_win_x64 = format!("Misty_{version}_x64-setup.exe");
    let default_win_arm = format!("Misty_{version}_arm64-setup.exe");
    let win_x64_exe = find_asset(manifests, WINDOWS_PLATFORM, |name| name.ends_with(".exe"));
    let win_arm_exe = find_asset(manifests, WINDOWS_ARM_PLATFORM, |name| {
        name.ends_with(".exe")
    });
    let win_x64_name = win_x64_exe
        .map(|f| f.name.as_str())
        .unwrap_or(&default_win_x64);
    let win_arm_name = win_arm_exe
        .map(|f| f.name.as_str())
        .unwrap_or(&default_win_arm);
    let win_x64_sha = win_x64_exe.map(|f| f.sha256.as_str()).unwrap_or("");
    let win_arm_sha = win_arm_exe.map(|f| f.sha256.as_str()).unwrap_or("");

    let win_x64_auto = scoop_version_template(win_x64_name, version);
    let win_arm_auto = scoop_version_template(win_arm_name, version);

    let scoop_dir = packaging.join("scoop/bucket");
    fs::create_dir_all(&scoop_dir)?;
    let scoop = serde_json::json!({
        "version": version,
        "description": "Misty desktop app and agent host — build together with AI.",
        "homepage": HOMEPAGE,
        "license": "Proprietary",
        "architecture": {
            "64bit": {
                "url": format!("https://github.com/{PUBLIC_REPOSITORY}/releases/download/{tag}/{win_x64_name}"),
                "hash": win_x64_sha
            },
            "arm64": {
                "url": format!("https://github.com/{PUBLIC_REPOSITORY}/releases/download/{tag}/{win_arm_name}"),
                "hash": win_arm_sha
            }
        },
        "installer": { "args": ["/S", "/D=$dir"] },
        "uninstaller": { "file": "uninstall.exe", "args": ["/S"] },
        "shortcuts": [["misty-desktop.exe", "Misty"]],
        "checkver": {
            "github": format!("https://github.com/{PUBLIC_REPOSITORY}"),
            "regex": "/releases/tag/misty-v([\\d.]+(?:-[0-9A-Za-z.-]+)?)"
        },
        "autoupdate": {
            "architecture": {
                "64bit": {
                    "url": format!("https://github.com/{PUBLIC_REPOSITORY}/releases/download/{tag_scoop}/{win_x64_auto}")
                },
                "arm64": {
                    "url": format!("https://github.com/{PUBLIC_REPOSITORY}/releases/download/{tag_scoop}/{win_arm_auto}")
                }
            }
        }
    });
    fs::write(
        scoop_dir.join("misty.json"),
        format!("{}\n", serde_json::to_string_pretty(&scoop)?),
    )
    .context("could not write Scoop manifest")?;

    let npm_pkg_path = packaging.join("npm/package.json");
    if npm_pkg_path.exists() {
        if let Ok(raw) = fs::read_to_string(&npm_pkg_path) {
            if let Ok(mut pkg) = serde_json::from_str::<serde_json::Value>(&raw) {
                pkg["version"] = serde_json::Value::String(version.clone());
                pkg["homepage"] = serde_json::Value::String(HOMEPAGE.to_owned());
                fs::write(
                    &npm_pkg_path,
                    format!("{}\n", serde_json::to_string_pretty(&pkg)?),
                )?;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::tests::manifest;

    fn platform_with(platform: &str, files: &[(&str, &str)]) -> PlatformManifest {
        PlatformManifest {
            version: "1.2.3".to_owned(),
            tag: "misty-v1.2.3".to_owned(),
            platform: platform.to_owned(),
            source_commit: "commit".to_owned(),
            updater_asset: String::new(),
            signature_asset: String::new(),
            files: files
                .iter()
                .map(|(name, sha)| ArtifactRecord {
                    name: (*name).to_owned(),
                    sha256: (*sha).to_owned(),
                    bytes: 1,
                })
                .collect(),
        }
    }

    #[test]
    fn writes_cask_formula_scoop_and_npm_with_real_filenames_and_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let npm_dir = dir.path().join("packaging/npm");
        fs::create_dir_all(&npm_dir).unwrap();
        fs::write(
            npm_dir.join("package.json"),
            r#"{"name":"@misty-org/cli","version":"0.1.0","homepage":"https://misty.app"}"#,
        )
        .unwrap();

        let release = manifest(
            "1.2.3",
            &[
                MACOS_PLATFORM,
                MACOS_INTEL_PLATFORM,
                WINDOWS_PLATFORM,
                WINDOWS_ARM_PLATFORM,
                LINUX_PLATFORM,
                LINUX_ARM_PLATFORM,
            ],
        );
        let manifests = vec![
            platform_with(
                MACOS_PLATFORM,
                &[
                    ("Misty_1.2.3_aarch64.dmg", "arm-dmg-sha"),
                    ("misty-agents-macos-aarch64", "mac-arm-host-sha"),
                ],
            ),
            platform_with(
                MACOS_INTEL_PLATFORM,
                &[("Misty_1.2.3_x64.dmg", "x64-dmg-sha")],
            ),
            platform_with(
                WINDOWS_PLATFORM,
                &[("Misty_1.2.3_x64-custom.exe", "win-x64-sha")],
            ),
            platform_with(
                WINDOWS_ARM_PLATFORM,
                &[("Misty_1.2.3_arm64-setup.exe", "win-arm-sha")],
            ),
            platform_with(
                LINUX_PLATFORM,
                &[("misty-agents-linux-x86_64", "linux-x64-host-sha")],
            ),
        ];

        write_package_manifests(dir.path(), &release, &manifests).unwrap();

        let cask =
            fs::read_to_string(dir.path().join("packaging/homebrew/Casks/misty.rb")).unwrap();
        assert!(cask.contains("homepage \"https://mistysys.com\""));
        assert!(cask.contains("releases/download/misty-v#{version}/Misty_#{version}_#{arch}.dmg"));
        assert!(cask.contains("arm-dmg-sha"));
        assert!(cask.contains("x64-dmg-sha"));
        assert!(cask.contains("livecheck do"));
        assert!(cask.contains("zap trash:"));
        assert!(!cask.contains("misty.app"));

        let formula =
            fs::read_to_string(dir.path().join("packaging/homebrew/Formula/misty-host.rb"))
                .unwrap();
        assert!(formula.contains("homepage \"https://mistysys.com\""));
        assert!(formula.contains("version \"1.2.3\""));
        assert!(formula.contains("releases/download/misty-v#{version}/misty-agents-macos-aarch64"));
        assert!(formula.contains("sha256 \"mac-arm-host-sha\""));
        assert!(formula.contains("releases/download/misty-v#{version}/misty-agents-linux-x86_64"));
        assert!(formula.contains("sha256 \"linux-x64-host-sha\""));
        assert!(!formula.contains(".tar.gz"));

        let scoop: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(dir.path().join("packaging/scoop/bucket/misty.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(scoop["homepage"], "https://mistysys.com");
        assert_eq!(
            scoop["architecture"]["64bit"]["url"],
            "https://github.com/misty-org/misty/releases/download/misty-v1.2.3/Misty_1.2.3_x64-custom.exe"
        );
        assert_eq!(scoop["architecture"]["64bit"]["hash"], "win-x64-sha");
        assert_eq!(
            scoop["autoupdate"]["architecture"]["64bit"]["url"],
            "https://github.com/misty-org/misty/releases/download/misty-v$version/Misty_$version_x64-custom.exe"
        );
        assert!(scoop["checkver"]["github"]
            .as_str()
            .unwrap()
            .contains("misty-org/misty"));

        let npm: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(npm_dir.join("package.json")).unwrap())
                .unwrap();
        assert_eq!(npm["version"], "1.2.3");
        assert_eq!(npm["homepage"], "https://mistysys.com");
    }
}

use std::{collections::BTreeMap, env, path::Path};

use anyhow::{bail, Result};

use crate::{process::CommandSpec, workspace::Workspace};

use super::config;

pub(super) fn check(workspace: &Workspace) -> Result<()> {
    let mut required = vec![
        "MISTY_RELEASE_WEB_URL",
        "TAURI_SIGNING_PUBLIC_KEY",
        "TAURI_SIGNING_PRIVATE_KEY",
    ];
    if cfg!(target_os = "macos") {
        required.extend(["APPLE_SIGNING_IDENTITY", "MISTY_NOTARY_KEYCHAIN_PROFILE"]);
    } else if cfg!(windows) && super::windows_signing::configured() {
        required.push("WINDOWS_TIMESTAMP_URL");
    }
    let values: BTreeMap<_, _> = env::vars().collect();
    let missing = missing_inputs(&required, &values);
    if !missing.is_empty() {
        bail!("Release configuration is incomplete: {}. Set these once in release.env in the data folder's .env/client (mode 600); values are never printed.", missing.join(", "));
    }
    config::build()?;
    config::public_environment()?;
    let key = &values["TAURI_SIGNING_PRIVATE_KEY"];
    if (key.starts_with('/')
        || key.starts_with("./")
        || key.starts_with("../")
        || key.contains('\\'))
        && !Path::new(key).is_file()
    {
        bail!("TAURI_SIGNING_PRIVATE_KEY points to a missing file");
    }
    CommandSpec::new("gh")
        .args(["auth", "status"])
        .capture(&workspace.misty)?;
    CommandSpec::new("cargo")
        .args(["cyclonedx", "--version"])
        .capture(&workspace.misty)?;
    if cfg!(target_os = "macos") && crate::zig::path().is_none() {
        bail!(
            "Install Zig 0.16 for misty-agents' terminal emulator first: brew install {}",
            crate::zig::FORMULA
        );
    }
    let targets = CommandSpec::new("rustup")
        .args(["target", "list", "--installed"])
        .capture(&workspace.misty)?;
    let required_targets: &[&str] = if cfg!(target_os = "macos") {
        &["aarch64-apple-darwin", "x86_64-apple-darwin"]
    } else if cfg!(windows) {
        &["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"]
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        &["x86_64-unknown-linux-gnu"]
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        &["aarch64-unknown-linux-gnu"]
    } else {
        bail!("Desktop releases must be built on macOS, Windows or Linux");
    };
    let missing = required_targets
        .iter()
        .filter(|target| !targets.lines().any(|line| line.trim() == **target))
        .copied()
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        bail!(
            "Install release targets first: rustup target add {}",
            missing.join(" ")
        );
    }
    if cfg!(target_os = "macos") {
        let identity = &values["APPLE_SIGNING_IDENTITY"];
        if identity == "-" {
            bail!("Release signing requires a Developer ID identity, not ad-hoc signing");
        }
        let identities = CommandSpec::new("security")
            .args(["find-identity", "-v", "-p", "codesigning"])
            .capture(&workspace.misty)?;
        if !identities
            .lines()
            .any(|line| line.contains(identity) && line.contains("Developer ID Application"))
        {
            bail!("APPLE_SIGNING_IDENTITY must match an installed Developer ID Application certificate");
        }
        CommandSpec::new("xcrun")
            .args(["--find", "notarytool"])
            .capture(&workspace.misty)?;
    }
    if cfg!(windows) && super::windows_signing::configured() {
        super::windows_signing::signtool()?;
        super::windows_signing::check_certificate(
            workspace,
            values["WINDOWS_CERTIFICATE_THUMBPRINT"].trim(),
        )?;
    }
    println!("Local release inputs and build tools are ready. Notarization credentials are checked by Apple during submission.");
    Ok(())
}

fn missing_inputs<'a>(required: &[&'a str], values: &BTreeMap<String, String>) -> Vec<&'a str> {
    required
        .iter()
        .copied()
        .filter(|name| {
            values
                .get(*name)
                .is_none_or(|value| value.trim().is_empty())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_all_missing_names_without_secret_values() {
        let values = BTreeMap::from([
            ("KEY".into(), "secret-value".into()),
            ("EMPTY".into(), " ".into()),
        ]);
        assert_eq!(
            missing_inputs(&["KEY", "EMPTY", "URL"], &values),
            vec!["EMPTY", "URL"]
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn ready() -> (
        crate::release::tests::App,
        std::sync::MutexGuard<'static, ()>,
    ) {
        let app = crate::release::tests::app("1.2.3");
        crate::release::tests::ready_tools(&app.fake);
        let guard = crate::release::tests::locked();
        crate::release::tests::release_env();
        (app, guard)
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_ready_computer_passes_and_asks_each_tool() {
        let (app, _guard) = ready();
        check(&app.workspace).unwrap();
        for call in [
            "gh auth status",
            "cargo cyclonedx --version",
            "rustup target list",
        ] {
            assert!(app.fake.called(call), "{call}");
        }
        if cfg!(target_os = "macos") {
            for call in [
                "security find-identity -v -p codesigning",
                "xcrun --find notarytool",
            ] {
                assert!(app.fake.called(call), "{call}");
            }
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn missing_inputs_are_named_together() {
        let (app, _guard) = ready();
        std::env::remove_var("TAURI_SIGNING_PRIVATE_KEY");
        std::env::set_var("MISTY_RELEASE_WEB_URL", " ");
        let error = check(&app.workspace).unwrap_err().to_string();
        crate::release::tests::release_env();
        assert!(error.contains("MISTY_RELEASE_WEB_URL, TAURI_SIGNING_PRIVATE_KEY"));
        assert!(!app.fake.called("gh"));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_signing_key_path_must_exist() {
        let (app, _guard) = ready();
        std::env::set_var("TAURI_SIGNING_PRIVATE_KEY", "./missing.key");
        let error = check(&app.workspace).unwrap_err().to_string();
        crate::release::tests::release_env();
        assert!(error.contains("missing file"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn every_release_target_must_be_installed() {
        let (app, _guard) = ready();
        app.fake
            .answer("rustup-target-list", "wasm32-unknown-unknown\n");
        let error = check(&app.workspace).unwrap_err().to_string();
        assert!(error.contains("rustup target add"));
        assert!(error.contains("aarch64-apple-darwin x86_64-apple-darwin"));
    }

    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    #[test]
    fn linux_can_build_a_desktop_release() {
        let (app, _guard) = ready();
        check(&app.workspace).unwrap();
        for call in [
            "gh auth status",
            "cargo cyclonedx --version",
            "rustup target list",
        ] {
            assert!(app.fake.called(call), "{call}");
        }
        app.fake
            .answer("rustup-target-list", "wasm32-unknown-unknown\n");
        let error = check(&app.workspace).unwrap_err().to_string();
        assert!(error.contains("rustup target add"));
        let expected = if cfg!(target_arch = "aarch64") {
            "aarch64-unknown-linux-gnu"
        } else {
            "x86_64-unknown-linux-gnu"
        };
        assert!(error.contains(expected));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_failing_tool_stops_the_check() {
        let (app, _guard) = ready();
        app.fake.fail("gh-auth", 1);
        assert!(check(&app.workspace).is_err());
        assert!(!app.fake.called("rustup"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_release_needs_a_developer_id() {
        let (app, _guard) = ready();
        std::env::set_var("APPLE_SIGNING_IDENTITY", "-");
        let error = check(&app.workspace).unwrap_err().to_string();
        assert!(error.contains("not ad-hoc"));
        std::env::set_var(
            "APPLE_SIGNING_IDENTITY",
            "Developer ID Application: Someone Else",
        );
        let error = check(&app.workspace).unwrap_err().to_string();
        crate::release::tests::release_env();
        assert!(error.contains("installed Developer ID Application"));
    }
}

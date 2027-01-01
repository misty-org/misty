use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::{
    process::{npm, CommandSpec},
    workspace::Workspace,
};

use super::config;

const DEFAULT_WEBSITE: &str = "https://mistysys.com";

pub fn run(workspace: &Workspace) -> Result<PathBuf> {
    workspace.validate()?;
    let temporary = tempfile::Builder::new()
        .prefix("misty-test-build-")
        .tempdir()?;
    let config_path = temporary.path().join("tauri.test.conf.json");
    std::fs::write(
        &config_path,
        serde_json::to_vec_pretty(&config::test_build())?,
    )?;
    let website =
        std::env::var("MISTY_RELEASE_WEB_URL").unwrap_or_else(|_| DEFAULT_WEBSITE.to_owned());
    let mut command = crate::zig::with_zig(CommandSpec::new(npm()))
        .args(["run", "tauri", "--", "build"])
        .args(bundle_arguments())
        .arg("--config")
        .arg(config_path.as_os_str())
        .arg("--ci")
        .env("MISTY_PUBLIC_URL", website);
    if let Ok(identity) = std::env::var("MISTY_DEV_SIGNING_IDENTITY") {
        command = command.env("APPLE_SIGNING_IDENTITY", identity);
    }
    command.run(&workspace.misty)?;
    built_app(&workspace.misty.join("desktop/src-tauri/target/release"))
}

fn bundle_arguments() -> &'static [&'static str] {
    if cfg!(windows) {
        &["--bundles", "nsis"]
    } else if cfg!(target_os = "macos") {
        &["--bundles", "app"]
    } else {
        &["--no-bundle"]
    }
}

fn built_app(output: &Path) -> Result<PathBuf> {
    let (folder, extension) = if cfg!(windows) {
        (output.join("bundle/nsis"), "exe")
    } else if cfg!(target_os = "macos") {
        (output.join("bundle/macos"), "app")
    } else {
        return Ok(output.join("misty-desktop"));
    };
    newest_with_extension(&folder, extension)
        .with_context(|| format!("the build left no .{extension} in {}", folder.display()))
}

fn newest_with_extension(folder: &Path, extension: &str) -> Option<PathBuf> {
    std::fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|value| value == extension))
        .max_by_key(|path| path.metadata().and_then(|file| file.modified()).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_this_builds_installer_over_older_ones() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(newest_with_extension(folder.path(), "exe"), None);
        std::fs::write(folder.path().join("Misty_0.1.0_x64-setup.exe"), "").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let newest = folder.path().join("Misty_0.2.0_x64-setup.exe");
        std::fs::write(&newest, "").unwrap();
        std::fs::write(folder.path().join("notes.txt"), "").unwrap();
        assert_eq!(newest_with_extension(folder.path(), "exe"), Some(newest));
    }

    #[test]
    fn each_system_bundles_its_own_installer() {
        let arguments = bundle_arguments();
        if cfg!(target_os = "macos") {
            assert_eq!(arguments, ["--bundles", "app"]);
        } else if cfg!(windows) {
            assert_eq!(arguments, ["--bundles", "nsis"]);
        }
        let folder = tempfile::tempdir().unwrap();
        if cfg!(any(target_os = "macos", windows)) {
            assert!(built_app(folder.path())
                .unwrap_err()
                .to_string()
                .contains("the build left no"));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_test_build_uses_the_test_config_and_returns_the_app() {
        let app = crate::release::tests::app("1.2.3");
        app.fake.write(
            "desktop/src-tauri/target/release/bundle/macos/Misty.app/Contents/Info.plist",
            "",
        );
        let _guard = crate::release::tests::locked();
        std::env::remove_var("MISTY_RELEASE_WEB_URL");
        std::env::set_var("MISTY_DEV_SIGNING_IDENTITY", "Apple Development: Misty");
        let built = run(&app.workspace);
        std::env::remove_var("MISTY_DEV_SIGNING_IDENTITY");
        assert_eq!(
            built.unwrap(),
            app.fake
                .path("desktop/src-tauri/target/release/bundle/macos/Misty.app")
        );
        assert!(app
            .fake
            .called("npm run tauri -- build --bundles app --config"));
        app.fake.fail("npm-run", 1);
        assert!(run(&app.workspace).is_err());
    }
}

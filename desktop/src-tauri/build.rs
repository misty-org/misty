#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::{
    env,
    path::{Path, PathBuf},
};

fn main() {
    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    expose_public_app_configuration();
    reserve_desktop_programs(&manifest_dir);
    know_linux_programs(&manifest_dir);
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        for framework in [
            "AppKit",
            "AVFoundation",
            "Carbon",
            "CoreGraphics",
            "Security",
            "ApplicationServices",
            "CoreImage",
            "CoreMedia",
            "CoreVideo",
            "NaturalLanguage",
            "UserNotifications",
        ] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_common_controls_manifest();
        let windows = tauri_build::WindowsAttributes::new_without_app_manifest();
        tauri_build::try_build(sandbox_attributes().windows_attributes(windows))
            .expect("tauri build failed");
    } else {
        tauri_build::try_build(sandbox_attributes()).expect("tauri build failed");
    }
}

fn sandbox_attributes() -> tauri_build::Attributes {
    println!("cargo:rerun-if-changed=permissions");
    println!("cargo:rerun-if-changed=capabilities");
    const APP_COMMANDS: &[&str] = include!("permissions/app_commands.in");
    let actions = std::fs::read_to_string("permissions/actions/actions.toml")
        .expect("permissions/actions/actions.toml");
    let missing: Vec<&str> = APP_COMMANDS
        .iter()
        .copied()
        .filter(|command| !actions.contains(&format!("\"allow-{}\"", command.replace('_', "-"))))
        .collect();
    assert!(
        missing.is_empty(),
        "these commands are in permissions/app_commands.in but in no set in permissions/actions/actions.toml, so the app would refuse them: {}",
        missing.join(", ")
    );
    tauri_build::Attributes::new()
        .capabilities_path_pattern("./capabilities/*.json")
        .app_manifest(
            tauri_build::AppManifest::new()
                .commands(APP_COMMANDS)
                .permissions_path_pattern("./permissions/*/*.toml"),
        )
}

fn embed_common_controls_manifest() {
    let compatibility =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"))
            .join("packaging")
            .join("windows")
            .join("compatibility.manifest");
    println!("cargo:rerun-if-changed={}", compatibility.display());
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
    );
    println!(
        "cargo:rustc-link-arg=/MANIFESTINPUT:{}",
        compatibility.display()
    );
}

fn expose_public_app_configuration() {
    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let app_folder = manifest_dir.ancestors().nth(2).unwrap_or(Path::new("."));
    let app_env_path = app_folder.join(".env");
    if app_env_path.exists() {
        println!("cargo:rerun-if-changed={}", app_env_path.display());
    } else {
        println!("cargo:rerun-if-changed=build.rs");
    }
    let key = "MISTY_RELEASE_CHANNEL";
    println!("cargo:rerun-if-env-changed={key}");
    let value = env::var(key)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| read_env_value(&app_env_path, key));
    if let Some(value) = value {
        println!("cargo:rustc-env={key}={value}");
    }
}

fn read_env_value(path: &Path, key: &str) -> Option<String> {
    let contents = std::fs::read_to_string(path).ok()?;
    contents.lines().find_map(|line| {
        let (candidate, raw) = line.split_once('=')?;
        if candidate.trim() != key {
            return None;
        }
        let value = raw
            .trim()
            .trim_matches(|character| character == '"' || character == '\'')
            .to_owned();
        (!value.is_empty()).then_some(value)
    })
}

fn reserve_desktop_programs(manifest_dir: &Path) {
    let target = env::var("TARGET").expect("Cargo target");
    let suffix = if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        ".exe"
    } else {
        ""
    };
    let folder = manifest_dir.join("target").join("workers");
    std::fs::create_dir_all(&folder).expect("make the misty-agents folder");
    for program in ["misty-agents"] {
        let placed = folder.join(format!("{program}-{target}{suffix}"));
        if !placed.exists() {
            std::fs::write(&placed, b"").expect("reserve desktop sidecar for the bundle");
        }
    }
}

/// Keeps the checksums of the programs for Linux servers, which `tasks/linux_agents.sh program` made.
fn know_linux_programs(manifest_dir: &Path) {
    let folder = manifest_dir.join("target/linux-agents");
    // Watched as a folder, since a missing file would run this again for every build.
    std::fs::create_dir_all(&folder).expect("make the folder for Linux programs");
    println!("cargo:rerun-if-changed={}", folder.display());
    let sums = std::fs::read_to_string(folder.join("SHA256SUMS")).unwrap_or_default();
    for arch in ["x86_64", "aarch64"] {
        let file = format!("misty-agents-linux-{arch}");
        let sum = sums.lines().find_map(|line| {
            let (sum, name) = line.split_once("  ")?;
            (name == file && sum.len() == 64).then_some(sum)
        });
        match sum {
            Some(sum) => println!(
                "cargo:rustc-env=MISTY_LINUX_AGENTS_{}_SHA256={sum}",
                arch.to_uppercase()
            ),
            None if env::var("PROFILE").as_deref() == Ok("release") => println!(
                "cargo:warning=No {file}: this build can't set up those servers. See packaging/README.md."
            ),
            None => {}
        }
    }
}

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
    reserve_agents_program(&manifest_dir);
    pack_agent_catalog(&manifest_dir);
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
    println!("cargo:rerun-if-changed=tauri-permissions");
    const APP_COMMANDS: &[&str] = include!("tauri-permissions/app_commands.in");
    let actions = std::fs::read_to_string("tauri-permissions/actions/actions.toml")
        .expect("tauri-permissions/actions/actions.toml");
    let missing: Vec<&str> = APP_COMMANDS
        .iter()
        .copied()
        .filter(|command| !actions.contains(&format!("\"allow-{}\"", command.replace('_', "-"))))
        .collect();
    assert!(
        missing.is_empty(),
        "these commands are in tauri-permissions/app_commands.in but in no set in tauri-permissions/actions/actions.toml, so the app would refuse them: {}",
        missing.join(", ")
    );
    tauri_build::Attributes::new()
        .capabilities_path_pattern("./tauri-permissions/capabilities/*.json")
        .app_manifest(
            tauri_build::AppManifest::new()
                .commands(APP_COMMANDS)
                .permissions_path_pattern("./tauri-permissions/*/*.toml"),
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
    let app_folder = manifest_dir.parent().unwrap_or(Path::new("."));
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

fn reserve_agents_program(manifest_dir: &Path) {
    let target = env::var("TARGET").expect("Cargo target");
    let suffix = if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        ".exe"
    } else {
        ""
    };
    let folder = manifest_dir.join("target").join("workers");
    std::fs::create_dir_all(&folder).expect("make the misty-agents folder");
    let placed = folder.join(format!("misty-agents-{target}{suffix}"));
    if !placed.exists() {
        std::fs::write(&placed, b"").expect("reserve misty-agents for the bundle");
    }
}

fn pack_agent_catalog(manifest_dir: &Path) {
    let source = manifest_dir
        .join("resources")
        .join("agent-catalogs")
        .join("agency-agents");
    println!("cargo:rerun-if-changed={}", source.display());
    let mut files = Vec::new();
    let mut folders = vec![source.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("read the persona catalog") {
            let path = entry.expect("read the persona catalog").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.file_name().is_some_and(|name| name != ".DS_Store") {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut archive = tar::Builder::new(Vec::new());
    for path in &files {
        let name = path
            .strip_prefix(&source)
            .expect("a catalog file inside the catalog")
            .to_str()
            .expect("a catalog file's name is text")
            .replace('\\', "/");
        let bytes = std::fs::read(path).expect("read a catalog file");
        let mut header = tar::Header::new_ustar();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(0);
        header.set_entry_type(tar::EntryType::Regular);
        archive
            .append_data(&mut header, &name, bytes.as_slice())
            .expect("pack a catalog file");
    }
    let packed = archive.into_inner().expect("pack the persona catalog");
    let compressed = zstd::bulk::compress(&packed, 19).expect("compress the persona catalog");
    let folder = manifest_dir
        .join("target")
        .join("bundled")
        .join("agent-catalogs");
    std::fs::create_dir_all(&folder).expect("make the persona catalog's folder");
    let archive_path = folder.join("agency-agents.tar.zst");
    if std::fs::read(&archive_path).ok().as_deref() != Some(compressed.as_slice()) {
        std::fs::write(&archive_path, &compressed).expect("write the persona catalog");
    }
    println!(
        "cargo:rustc-env=MISTY_AGENT_CATALOG={}",
        archive_path.display()
    );
}

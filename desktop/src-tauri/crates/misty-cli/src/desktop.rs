use std::{
    env, fs,
    net::TcpListener,
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};
use serde_json::json;
use walkdir::WalkDir;

use crate::{
    environment,
    process::{npm, CommandSpec},
    workspace::Workspace,
};

pub fn dev(workspace: &Workspace, route: Option<&str>) -> Result<()> {
    validate_route(route)?;
    let port = available_port(
        env::var("MISTY_DESKTOP_DEV_PORT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(5173),
    )?;
    let route = route
        .map(str::to_owned)
        .or_else(|| env::var("MISTY_DESKTOP_INITIAL_ROUTE").ok())
        .unwrap_or_default();
    validate_route((!route.is_empty()).then_some(route.as_str()))?;

    let temporary = tempfile::Builder::new()
        .prefix("misty-tauri-dev-")
        .tempdir()?;
    let config_path = temporary.path().join("tauri.dev.conf.json");
    let config = json!({
        "build": {
            "devUrl": format!("http://127.0.0.1:{port}{route}"),
        }
    });
    fs::write(&config_path, serde_json::to_vec_pretty(&config)?)?;

    let mut command = crate::zig::with_zig(CommandSpec::new("node"))
        .args(["scripts/tauri.ts", "dev", "--config"])
        .arg(config_path.as_os_str())
        .env("MISTY_DESKTOP_DEV_PORT", port.to_string());
    for (name, value) in development_addresses(workspace) {
        if env::var_os(name).is_none() {
            command = command.env(name, value);
        }
    }
    command.run(&workspace.misty)
}

pub(crate) fn development_addresses(workspace: &Workspace) -> Vec<(&'static str, String)> {
    let values = environment::settings(workspace).unwrap_or_default();
    let api = environment::dev_origin(&values).map(|origin| format!("{origin}/v1"));
    api.map(|api| ("MISTY_PUBLIC_API_URL", api))
        .into_iter()
        .collect()
}

pub fn clean(workspace: &Workspace, apply: bool) -> Result<()> {
    let root = &workspace.misty;
    let mut candidates = vec![
        "dist",
        "build",
        ".vite",
        "node_modules/.vite",
        "desktop/src-tauri/target",
    ]
    .into_iter()
    .map(|path| root.join(path))
    .collect::<Vec<_>>();
    collect_named(root, ".DS_Store", false, &mut candidates);
    candidates.sort();
    candidates.dedup();

    for path in candidates.into_iter().filter(|path| path.exists()) {
        let relative = safe_relative(root, &path)?;
        if apply {
            if path.is_dir() {
                fs::remove_dir_all(&path)?;
            } else {
                fs::remove_file(&path)?;
            }
            println!("removed {relative}");
        } else {
            println!("would remove {relative}");
        }
    }
    if !apply {
        println!("Run again with --apply to remove these generated files.");
    }
    Ok(())
}

pub fn sync_icons(workspace: &Workspace, source: Option<&Path>) -> Result<()> {
    let canonical = workspace.misty.join("desktop/src-tauri/icons/icon.icns");
    let source = source
        .map(Path::to_path_buf)
        .unwrap_or_else(|| canonical.clone());
    let source_is_canonical = source.canonicalize()? == canonical.canonicalize()?;
    let contents = fs::read(&source)
        .with_context(|| format!("could not read app icon {}", source.display()))?;
    let png = largest_png_variant(&contents)?;
    let temporary = tempfile::Builder::new().prefix("misty-icons-").tempdir()?;
    let master = temporary.path().join("misty-icon.png");
    fs::write(&master, png)?;
    CommandSpec::new(npm())
        .args(["run", "tauri", "--", "icon"])
        .arg(master.as_os_str())
        .run(&workspace.misty)?;
    if source_is_canonical {
        fs::write(&canonical, &contents)?;
    } else {
        fs::copy(&source, &canonical)?;
    }
    println!("Desktop icons are synchronized.");
    Ok(())
}

fn validate_route(route: Option<&str>) -> Result<()> {
    let Some(route) = route else {
        return Ok(());
    };
    if !route.starts_with('/') || route.starts_with("//") || route.contains("://") {
        bail!("desktop route must be an absolute in-app path");
    }
    Ok(())
}

pub(crate) fn available_port(start: u16) -> Result<u16> {
    for port in start..start.saturating_add(50) {
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Ok(port);
        }
    }
    bail!("no available desktop dev port found from {start}");
}

fn safe_relative(root: &Path, path: &Path) -> Result<String> {
    let relative = path
        .strip_prefix(root)
        .with_context(|| format!("cleanup path escaped repository: {}", path.display()))?;
    let label = relative.to_string_lossy().replace('\\', "/");
    if label.is_empty()
        || label == "node_modules"
        || label.contains(".env")
        || label.to_ascii_lowercase().contains("signing")
    {
        bail!("refusing unsafe cleanup path: {label}");
    }
    Ok(label)
}

fn collect_named(root: &Path, name: &str, directories: bool, output: &mut Vec<PathBuf>) {
    if !root.exists() {
        return;
    }
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            !matches!(
                entry.file_name().to_str(),
                Some(".git" | "node_modules" | "target")
            )
        })
        .filter_map(Result::ok)
    {
        if entry.file_name() == name
            && ((directories && entry.file_type().is_dir())
                || (!directories && entry.file_type().is_file()))
        {
            output.push(entry.into_path());
        }
    }
}

fn largest_png_variant(icns: &[u8]) -> Result<&[u8]> {
    if icns.len() < 8 || &icns[..4] != b"icns" {
        bail!("source is not an ICNS file");
    }
    let preferred = [
        b"ic10", b"ic14", b"ic09", b"ic13", b"ic08", b"ic07", b"ic12", b"ic11",
    ];
    let mut variants = Vec::new();
    let mut offset = 8;
    while offset + 8 <= icns.len() {
        let kind = &icns[offset..offset + 4];
        let length = u32::from_be_bytes(icns[offset + 4..offset + 8].try_into()?) as usize;
        if length < 8 || offset + length > icns.len() {
            break;
        }
        variants.push((kind, &icns[offset + 8..offset + length]));
        offset += length;
    }
    for expected in preferred {
        if let Some((_, data)) = variants
            .iter()
            .find(|(kind, data)| *kind == expected && data.starts_with(b"\x89PNG\r\n\x1a\n"))
        {
            return Ok(data);
        }
    }
    bail!("ICNS file has no supported PNG variant")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_routes() {
        assert!(validate_route(Some("/spaces/demo")).is_ok());
        assert!(validate_route(Some("https://example.com")).is_err());
    }

    #[test]
    fn cleanup_refuses_repository_root() {
        let root = Path::new("/tmp/misty");
        assert!(safe_relative(root, root).is_err());
    }

    use std::{
        ffi::OsString,
        panic::{self, AssertUnwindSafe},
    };

    use crate::test_support::{self, Fake};

    fn workspace(root: &Path) -> Workspace {
        Workspace {
            root: root.to_path_buf(),
            misty: root.to_path_buf(),
            server: root.join("server"),
            website: root.join("misty-website"),
            features: root.join("desktop/src/features"),
            cli: root.join("cli"),
            cloud: root.join("misty-cloud"),
        }
    }

    fn with_env<T>(values: &[(&str, Option<&str>)], run: impl FnOnce() -> T) -> T {
        test_support::fake_tools();
        let _guard = test_support::env_lock();
        let previous: Vec<(String, Option<OsString>)> = values
            .iter()
            .map(|(name, _)| (name.to_string(), env::var_os(name)))
            .collect();
        for (name, value) in values {
            match value {
                Some(value) => env::set_var(name, value),
                None => env::remove_var(name),
            }
        }
        let result = panic::catch_unwind(AssertUnwindSafe(run));
        for (name, value) in previous {
            match value {
                Some(value) => env::set_var(name, value),
                None => env::remove_var(name),
            }
        }
        result.unwrap_or_else(|failure| panic::resume_unwind(failure))
    }

    fn entry(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut bytes = kind.to_vec();
        bytes.extend_from_slice(&((data.len() + 8) as u32).to_be_bytes());
        bytes.extend_from_slice(data);
        bytes
    }

    fn icns(entries: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = entries.concat();
        let mut bytes = b"icns".to_vec();
        bytes.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
        bytes.extend(body);
        bytes
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nbig";

    #[test]
    fn the_largest_png_in_an_icns_is_picked() {
        let file = icns(&[
            entry(b"ic07", b"\x89PNG\r\n\x1a\nsmall"),
            entry(b"ic10", PNG),
            entry(b"is32", b"raw"),
        ]);
        assert_eq!(largest_png_variant(&file).unwrap(), PNG);
        assert!(largest_png_variant(b"icns").is_err());
        assert!(largest_png_variant(b"notanicnsfile").is_err());
        assert!(largest_png_variant(&icns(&[entry(b"ic10", b"not a png")])).is_err());
        let mut truncated = icns(&[entry(b"ic10", PNG)]);
        truncated.truncate(truncated.len() - 2);
        assert!(largest_png_variant(&truncated).is_err());
    }

    #[test]
    fn icons_are_regenerated_from_the_app_icon() {
        let fake = Fake::new();
        let workspace = workspace(&fake.root);
        let icon = icns(&[entry(b"ic10", PNG)]);
        let canonical = fake.path("desktop/src-tauri/icons/icon.icns");
        fs::create_dir_all(canonical.parent().unwrap()).unwrap();
        fs::write(&canonical, &icon).unwrap();
        sync_icons(&workspace, None).unwrap();
        assert!(fake.called("npm run tauri -- icon "));
        assert_eq!(fs::read(&canonical).unwrap(), icon);

        let other = icns(&[entry(b"ic14", PNG), entry(b"ic08", b"x")]);
        let source = fake.path("new.icns");
        fs::write(&source, &other).unwrap();
        sync_icons(&workspace, Some(&source)).unwrap();
        assert_eq!(fs::read(&canonical).unwrap(), other);

        fs::write(&source, b"icns\0\0\0\x08").unwrap();
        assert!(sync_icons(&workspace, Some(&source)).is_err());
        assert!(sync_icons(&workspace, Some(&fake.path("missing.icns"))).is_err());
    }

    #[test]
    fn clean_lists_then_removes_generated_files() {
        let fake = Fake::new();
        let workspace = workspace(&fake.root);
        fake.write("dist/index.html", "");
        fake.write("node_modules/.vite/deps", "");
        fake.write("src/.DS_Store", "");
        fake.write("node_modules/pkg/.DS_Store", "");
        clean(&workspace, false).unwrap();
        assert!(fake.path("dist").exists());
        clean(&workspace, true).unwrap();
        assert!(!fake.path("dist").exists());
        assert!(!fake.path("node_modules/.vite").exists());
        assert!(!fake.path("src/.DS_Store").exists());
        assert!(fake.path("node_modules/pkg/.DS_Store").exists());

        let mut found = Vec::new();
        collect_named(&fake.root, "src", true, &mut found);
        assert_eq!(found, vec![fake.path("src")]);
        collect_named(&fake.path("absent"), "src", true, &mut found);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn cleanup_refuses_secrets_and_outside_paths() {
        let root = Path::new("/tmp/misty");
        assert_eq!(safe_relative(root, &root.join("dist")).unwrap(), "dist");
        for refused in ["node_modules", ".env/dev", "build/Signing"] {
            assert!(
                safe_relative(root, &root.join(refused)).is_err(),
                "{refused}"
            );
        }
        assert!(safe_relative(root, Path::new("/etc")).is_err());
        assert!(validate_route(None).is_ok());
        assert!(validate_route(Some("//host")).is_err());
        assert!(validate_route(Some("spaces")).is_err());
    }

    #[test]
    fn a_taken_port_moves_to_the_next() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let taken = listener.local_addr().unwrap().port();
        let port = available_port(taken).unwrap();
        assert_ne!(port, taken);
    }

    #[test]
    fn dev_starts_tauri_against_the_development_server() {
        let fake = Fake::new();
        let workspace = workspace(&fake.root);
        environment::set_policy(&workspace, "MISTY_URL", "api.example.com").unwrap();
        let free = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
            .to_string();
        with_env(
            &[
                ("MISTY_DESKTOP_DEV_PORT", Some(free.as_str())),
                ("MISTY_DESKTOP_INITIAL_ROUTE", Some("/spaces")),
                ("MISTY_PUBLIC_API_URL", None),
                ("MISTY_PUBLIC_URL", Some("https://override.example")),
            ],
            || {
                assert_eq!(
                    development_addresses(&workspace),
                    vec![(
                        "MISTY_PUBLIC_API_URL",
                        "https://api.example.com/v1".to_string()
                    )]
                );
                dev(&workspace, None).unwrap();
                dev(&workspace, Some("/files")).unwrap();
                assert!(dev(&workspace, Some("https://x")).is_err());
            },
        );
        assert!(fake.called("node scripts/tauri.ts dev --config "));
        with_env(
            &[
                ("MISTY_DESKTOP_DEV_PORT", Some(free.as_str())),
                ("MISTY_DESKTOP_INITIAL_ROUTE", Some("nope")),
            ],
            || assert!(dev(&workspace, None).is_err()),
        );
        assert!(development_addresses(&super::Workspace {
            server: fake.path("empty"),
            ..workspace.clone()
        })
        .is_empty());
    }
}

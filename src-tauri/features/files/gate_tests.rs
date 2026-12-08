#![allow(clippy::disallowed_methods)]

use std::path::{Component, Path, PathBuf};

const NEEDLE: &str = concat!("file_access", "::", "disk");

fn allowed(relative: &Path) -> bool {
    let mut parts = relative.components();
    matches!(
        parts.next(),
        Some(Component::Normal(first)) if first == "file_access" || first == "files"
    )
}

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(items) = std::fs::read_dir(folder) else {
        return;
    };
    for item in items.filter_map(Result::ok) {
        let path = item.path();
        let name = item.file_name();
        if name == "target" || name == "node_modules" {
            continue;
        }
        match item.file_type() {
            Ok(kind) if kind.is_dir() => rust_files(&path, found),
            Ok(kind) if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") => {
                found.push(path)
            }
            _ => {}
        }
    }
}

#[test]
fn only_files_reaches_the_disk() {
    let features = Path::new(env!("CARGO_MANIFEST_DIR")).join("features");
    let mut files = Vec::new();
    rust_files(&features, &mut files);
    let mut offenders = Vec::new();
    for path in files {
        let Ok(relative) = path.strip_prefix(&features) else {
            continue;
        };
        if allowed(relative) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if text.contains(NEEDLE) {
            offenders.push(relative.display().to_string());
        }
    }
    assert!(
        offenders.is_empty(),
        "only features/files may reach the disk; found it in: {offenders:?}"
    );
}

#[test]
fn the_allowed_places_are_files_and_the_gate() {
    assert!(allowed(Path::new("files/trash.rs")));
    assert!(allowed(Path::new("file_access/disk.rs")));
    assert!(!allowed(Path::new("agents/file_grants.rs")));
    assert!(!allowed(&Path::new("permissions").join("disk.rs")));
    assert!(!allowed(Path::new("agents/run_control/tool_policy.rs")));
}

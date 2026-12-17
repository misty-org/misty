// Match the host's own Cargo target and profile. A cross-target test must
// never pass by silently launching another architecture's debug binary.
#![allow(
    clippy::disallowed_methods,
    reason = "only inspects the test executable and matching fixture worker"
)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn find(program: &Path, package_target: &Path) -> Option<PathBuf> {
    let deps = program.parent()?;
    if deps.file_name()? != "deps" {
        return None;
    }
    let profile = deps.parent()?;
    let sibling = profile.join("misty-tui");
    let path = match std::fs::symlink_metadata(&sibling) {
        Ok(_) => sibling,
        // Keep the standalone TUI build flow only for the ordinary Cargo
        // layout, including explicit triples. Never guess a custom target.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let parent = profile.parent()?;
            let mut target = package_target.to_path_buf();
            if parent.file_name()? != "target" {
                if parent.parent()?.file_name()? != "target" {
                    return None;
                }
                target.push(parent.file_name()?);
            }
            target.join(profile.file_name()?).join("misty-tui")
        }
        Err(_) => return None,
    };
    let file = std::fs::symlink_metadata(&path).ok()?;
    (file.is_file() && file.len() > 0 && file.permissions().mode() & 0o111 != 0).then_some(path)
}

pub(crate) fn tui() -> PathBuf {
    let executable = std::env::current_exe().unwrap();
    let package =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/terminal-tui/target");
    find(&executable, &package)
        .expect("Build both desktop workers with node tasks/agents_program.ts dev for this target")
}

#[test]
fn selects_the_installed_sibling_or_matching_target_only() {
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("terminal/target");
    let install = |path: &Path| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"test").unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let debug = package.join("debug/misty-tui");
    install(&debug);
    let root = tmp.path().join("desktop/target");
    assert_eq!(find(&root.join("debug/deps/test"), &package), Some(debug));
    let target = "x86_64-apple-darwin/release";
    let test = root.join(target).join("deps/test");
    assert_eq!(find(&test, &package), None);
    let cross = package.join(target).join("misty-tui");
    install(&cross);
    assert_eq!(find(&test, &package), Some(cross));
    let sibling = root.join(target).join("misty-tui");
    install(&sibling);
    assert_eq!(find(&test, &package).as_ref(), Some(&sibling));
    std::fs::write(&sibling, []).unwrap();
    assert_eq!(find(&test, &package), None);
}

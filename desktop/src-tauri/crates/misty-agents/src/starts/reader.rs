//! What engine processes outside a turn still share: the capped line reader, the stderr tail and
//! the staging folders. Turns are read by the engine layer (`engine`).

use std::path::PathBuf;

/// Removes what programs that are gone by now were started with. Only the background program does, before it starts any.
pub fn sweep_staging_dirs() {
    crate::engine::private_files::sweep();
    let home = crate::starts::config::engine_support::paths::app_home();
    for name in ["claude-staging", "grok-staging", "codex-plan-staging"] {
        if let Err(error) = misty_core::files::fs::remove_dir_all(home.join(name)) {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(%error, name, "files of earlier agents couldn't be removed");
            }
        }
    }
}

pub fn cleanup_staged_files(paths: &[PathBuf]) {
    for path in paths {
        let result = if misty_core::files::fs::is_dir(path) {
            misty_core::files::fs::remove_dir_all(path)
        } else {
            misty_core::files::fs::remove_file(path)
        };
        if let Err(error) = result {
            if error.kind() != std::io::ErrorKind::NotFound {
                eprintln!(
                    "[engine] failed to remove staging path {}: {error}",
                    path.display()
                );
            }
        }
    }
}

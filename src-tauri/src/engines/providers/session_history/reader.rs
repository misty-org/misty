//! Budgeted traversal adapted from T3 AgentSessionScanner.ts. Read only the
//! named provider stores, never an arbitrary file from the renderer.
use super::*;
use std::{fs, io::Read};

const LIMIT: u64 = 32 * 1024 * 1024;
fn plain(path: &Path) -> bool {
    path.is_absolute()
        && fs::canonicalize(path).is_ok_and(|p| crate::project::workspace_spelling(&p) == path)
}
pub(super) fn contents(path: &Path, budget: &mut u64) -> Option<String> {
    let before = fs::symlink_metadata(path).ok()?;
    if !before.is_file() || before.len() == 0 || before.len() > LIMIT.min(*budget) || !plain(path) {
        return None;
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let f = options.open(path).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() != before.len() || !plain(path) {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.nlink() != 1 || m.dev() != before.dev() || m.ino() != before.ino() {
            return None;
        }
    }
    *budget -= m.len();
    let mut raw = String::new();
    (&f).take(m.len() + 1).read_to_string(&mut raw).ok()?;
    if raw.len() as u64 != m.len() || f.metadata().ok()?.modified().ok()? != m.modified().ok()? {
        return None;
    }
    Some(raw)
}


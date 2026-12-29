//! Which Git folders belong to a checkout, checked from both sides.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

const INVALID: &str = "Could not verify the linked checkout.";

/// A path without the prefix Windows gives a real path.
pub(crate) fn spelling(path: &Path) -> &Path {
    #[cfg(windows)]
    {
        dunce::simplified(path)
    }
    #[cfg(not(windows))]
    {
        path
    }
}

fn pointer(path: &Path, prefix: &str) -> Result<PathBuf, String> {
    let stat = fs::symlink_metadata(path).map_err(|_| INVALID)?;
    if !stat.is_file() || stat.len() > 16_384 {
        return Err(INVALID.into());
    }
    let raw = fs::read_to_string(path).map_err(|_| INVALID)?;
    let target = raw
        .trim_end_matches(['\r', '\n'])
        .strip_prefix(prefix)
        .ok_or(INVALID)?;
    if target.is_empty() || target.contains(['\r', '\n', '\0']) {
        return Err(INVALID.into());
    }
    // Git writes relative paths with '..' here. Check components before any
    // normalization so an intervening symlink cannot change their meaning.
    let mut checked = PathBuf::new();
    for part in path.parent().ok_or(INVALID)?.join(target).components() {
        use std::path::Component;
        match part {
            Component::CurDir => continue,
            Component::ParentDir if checked.pop() => continue,
            Component::ParentDir => return Err(INVALID.into()),
            _ => checked.push(part),
        }
        if matches!(part, Component::Normal(_))
            && fs::symlink_metadata(&checked)
                .map_err(|_| INVALID)?
                .file_type()
                .is_symlink()
        {
            return Err(INVALID.into());
        }
    }
    let resolved = checked.canonicalize().map_err(|_| INVALID)?;
    if spelling(&resolved) != spelling(&checked) {
        return Err(INVALID.into());
    }
    Ok(resolved)
}

// Validate both sides of a worktree link before libgit2 opens anything.
// A pasted .git file is not authority to follow an arbitrary pointer.
pub fn directories(
    root: &Path,
    allowed: &impl Fn(&Path) -> bool,
) -> Result<Option<(PathBuf, PathBuf)>, String> {
    if !allowed(root) || root.canonicalize().ok().as_deref() != Some(root) {
        return Err(INVALID.into());
    }
    let dot = root.join(".git");
    let meta = match fs::symlink_metadata(&dot) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(INVALID.into()),
    };
    let (admin, common) = if meta.is_dir() {
        (dot.clone(), dot)
    } else {
        let admin = pointer(&dot, "gitdir: ")?;
        if !allowed(&admin) {
            return Err(INVALID.into());
        }
        let common = pointer(&admin.join("commondir"), "")?;
        if !allowed(&common)
            || admin.parent() != Some(common.join("worktrees").as_path())
            || pointer(&admin.join("gitdir"), "")? != dot
        {
            return Err(INVALID.into());
        }
        (admin, common)
    };
    for path in [
        common.join("objects"),
        common.join("refs"),
        common.join("objects/info"),
    ] {
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_dir() => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(INVALID.into()),
        }
    }
    if !allowed(&common)
        || common.join("commondir").try_exists().unwrap_or(true)
        || common
            .join("objects/info/alternates")
            .try_exists()
            .unwrap_or(true)
    {
        return Err(INVALID.into());
    }
    for path in [
        admin.join("index"),
        admin.join("HEAD"),
        common.join("config"),
        common.join("packed-refs"),
        admin.join("config.worktree"),
    ] {
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(INVALID.into()),
        }
    }
    Ok(Some((admin, common)))
}

use std::{
    ffi::OsString,
    fs, io,
    path::{Component, Path, PathBuf, Prefix},
};

const MAX_LINKS: usize = 40;

pub fn is_local_path(path: &Path) -> bool {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => {
            matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        _ => true,
    }
}

fn absolute(path: &Path) -> io::Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    let path = absolute(path)?;
    if !is_local_path(&path) {
        return Ok(without_dots(path.components().collect::<Vec<_>>()));
    }
    #[cfg(target_os = "macos")]
    let path = asked_plainly(path)?;
    let real = follow(path, 0)?;
    #[cfg(target_os = "macos")]
    let real = on_its_own_volume(real);
    Ok(real)
}

/// Takes off the prefixes macOS allows in front of any path (`/.nofollow`, `/.resolve/1`), which
/// `realpath` leaves in place, so that every place has one spelling here. A path by number can't be
/// told from here, so it is refused.
#[cfg(target_os = "macos")]
fn asked_plainly(path: PathBuf) -> io::Result<PathBuf> {
    let mut path = path;
    loop {
        let mut parts = path.components();
        let (Some(Component::RootDir), Some(Component::Normal(first))) =
            (parts.next(), parts.next())
        else {
            return Ok(path);
        };
        match first.to_string_lossy().to_lowercase().as_str() {
            ".nofollow" => {}
            ".resolve" => {
                parts.next();
            }
            ".vol" => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "That path can't be used here.",
                ))
            }
            _ => return Ok(path),
        }
        path = Path::new("/").join(parts.as_path());
    }
}

/// The same place without `/System/Volumes/Data` in front, the drive the person's files are really
/// on, where macOS shows it as part of the one it starts from.
#[cfg(target_os = "macos")]
fn on_its_own_volume(real: PathBuf) -> PathBuf {
    use std::os::unix::fs::MetadataExt;
    const DATA: &str = "/System/Volumes/Data";
    let mut parts = real.components();
    let data = Path::new(DATA).components().all(|part| {
        parts
            .next()
            .is_some_and(|here| here.as_os_str().eq_ignore_ascii_case(part))
    });
    if !data {
        return real;
    }
    let inside = parts.as_path().to_path_buf();
    let place = |path: &Path| {
        let meta = fs::symlink_metadata(path).ok()?;
        Some((meta.dev(), meta.ino()))
    };
    // The nearest folder that exists says whether the two spellings are one place.
    let same = inside
        .ancestors()
        .filter(|part| !part.as_os_str().is_empty())
        .find_map(|part| {
            let there = place(&Path::new(DATA).join(part))?;
            Some(place(&Path::new("/").join(part)) == Some(there))
        });
    if same == Some(true) {
        Path::new("/").join(inside)
    } else {
        real
    }
}

pub fn resolve_parent(path: &Path) -> io::Result<PathBuf> {
    let path = absolute(path)?;
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => Ok(resolve(parent)?.join(name)),
        _ => resolve(&path),
    }
}

enum Part {
    Up,
    Name(OsString),
}

fn follow(path: PathBuf, links: usize) -> io::Result<PathBuf> {
    if links > MAX_LINKS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Too many links in this path.",
        ));
    }
    let mut missing = Vec::new();
    let mut current = path.as_path();
    loop {
        if let Ok(real) = fs::canonicalize(current) {
            return Ok(rejoin(real, missing));
        }
        if let Ok(target) = fs::read_link(current) {
            let target = match current.parent() {
                Some(parent) if !target.is_absolute() => parent.join(target),
                _ => target,
            };
            return follow(rejoin(target, missing), links + 1);
        }
        let Some(parent) = current.parent() else {
            return Ok(rejoin(current.to_path_buf(), missing));
        };
        missing.push(match current.components().next_back() {
            Some(Component::ParentDir) => Part::Up,
            Some(part) => Part::Name(part.as_os_str().to_owned()),
            None => return Ok(rejoin(current.to_path_buf(), missing)),
        });
        current = parent;
    }
}

fn rejoin(mut base: PathBuf, missing: Vec<Part>) -> PathBuf {
    for part in missing.into_iter().rev() {
        match part {
            Part::Up => {
                base.pop();
            }
            Part::Name(name) => base.push(name),
        }
    }
    base
}

fn without_dots(components: Vec<Component<'_>>) -> PathBuf {
    let mut result = PathBuf::new();
    for part in components {
        match part {
            Component::ParentDir => {
                result.pop();
            }
            Component::CurDir => {}
            part => result.push(part),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn every_other_spelling_macos_has_comes_back_to_one() {
        let folder = tempfile::tempdir().unwrap();
        let plain = fs::canonicalize(folder.path()).unwrap();
        fs::write(plain.join("a.txt"), b"a").unwrap();
        for name in ["a.txt", "not-there-yet.txt", "new/deeper/b.txt"] {
            let wanted = plain.join(name);
            let rest = wanted.display();
            for spelled in [
                format!("/System/Volumes/Data{rest}"),
                format!("/system/volumes/DATA{rest}"),
                format!("/.nofollow{rest}"),
                format!("/.nofollow/.nofollow{rest}"),
                format!("/.nofollow/System/Volumes/Data{rest}"),
                format!("/.resolve/1{rest}"),
                format!("/.resolve/2/System/Volumes/Data{rest}"),
            ] {
                assert_eq!(resolve(Path::new(&spelled)).unwrap(), wanted, "{spelled}");
                let parent = resolve_parent(Path::new(&spelled)).unwrap();
                assert_eq!(parent, wanted, "{spelled}");
            }
        }
        assert!(resolve(Path::new("/.vol/16777234/2")).is_err());
        let data = Path::new("/System/Volumes/Data");
        assert_eq!(resolve(data).unwrap(), data);
    }

    #[test]
    fn network_and_device_paths_are_never_local() {
        assert!(is_local_path(Path::new("/Users/me/Downloads")));
        assert!(is_local_path(Path::new("relative")));
        #[cfg(windows)]
        {
            assert!(is_local_path(Path::new(r"C:\Users\me\Downloads")));
            assert!(is_local_path(Path::new(r"\\?\C:\Users\me")));
            assert!(!is_local_path(Path::new(r"\\server\share\folder")));
            assert!(!is_local_path(Path::new(r"\\?\UNC\server\share")));
            assert!(!is_local_path(Path::new(r"\\.\pipe\name")));
        }
    }
}

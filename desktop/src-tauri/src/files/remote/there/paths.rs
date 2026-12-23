//! Paths on another computer, which may run another system. They are only read as text here; that
//! computer looks at its own disk.

/// A path that starts with a slash is from a system where a backslash may be part of a name.
fn cuts(path: &str) -> &'static [char] {
    if path.starts_with('/') {
        &['/']
    } else {
        &['/', '\\']
    }
}

fn plain(path: &str) -> &str {
    let cut = path.trim_end_matches(cuts(path));
    if cut.is_empty() || cut.ends_with(':') {
        path
    } else {
        cut
    }
}

pub(super) fn name_of(path: &str) -> &str {
    let path = plain(path);
    match path.rfind(cuts(path)) {
        Some(at) if at + 1 < path.len() => &path[at + 1..],
        _ => path,
    }
}

/// None for the top of a disk.
pub(super) fn parent_of(path: &str) -> Option<&str> {
    let path = plain(path);
    let at = path.rfind(cuts(path)).filter(|at| at + 1 < path.len())?;
    let parent = &path[..at];
    Some(if parent.is_empty() || parent.ends_with(':') {
        &path[..=at]
    } else {
        parent
    })
}

pub(super) fn joined(folder: &str, name: &str) -> String {
    let cut = if folder.starts_with('/') || !folder.contains('\\') {
        '/'
    } else {
        '\\'
    };
    if folder.ends_with(cuts(folder)) {
        format!("{folder}{name}")
    } else {
        format!("{folder}{cut}{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_of_either_system_are_taken_apart_and_put_together() {
        for (path, parent, name) in [
            ("/Users/ana/a.txt", Some("/Users/ana"), "a.txt"),
            ("/Users/ana/Work/", Some("/Users/ana"), "Work"),
            ("/a\\b.txt", Some("/"), "a\\b.txt"),
            ("/", None, "/"),
            ("C:\\Users\\ana", Some("C:\\Users"), "ana"),
            ("C:\\a.txt", Some("C:\\"), "a.txt"),
            ("C:\\", None, "C:\\"),
        ] {
            assert_eq!(parent_of(path), parent, "{path}");
            assert_eq!(name_of(path), name, "{path}");
        }
        assert_eq!(joined("/Users/ana", "b.txt"), "/Users/ana/b.txt");
        assert_eq!(joined("/", "b.txt"), "/b.txt");
        assert_eq!(joined("C:\\Users", "b.txt"), "C:\\Users\\b.txt");
        assert_eq!(joined("C:\\", "b.txt"), "C:\\b.txt");
    }
}

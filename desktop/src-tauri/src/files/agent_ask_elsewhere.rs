//! Folders on another of the owner's computers, which may run another system. Its disk can't be
//! looked at from here, so what is wrong with a name is read from the name alone, and that computer
//! checks the folder itself before it keeps a yes.
use std::path::{Path, PathBuf};

use crate::files::agent_authorize::shown;

const HOMES: [&str; 2] = ["users", "home"];
const DRIVES: &str = "volumes";

fn parts(path: &Path) -> Vec<String> {
    path.to_string_lossy()
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// "C:" is a drive, and what follows it is what the folder is called there.
fn below_drive(parts: &[String]) -> &[String] {
    match parts {
        [drive, rest @ ..] if drive.len() == 2 && drive.ends_with(':') => rest,
        _ => parts,
    }
}

fn full(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.starts_with('/')
        || (bytes.len() > 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'/' | b'\\'))
}

/// Refuses what no person is asked about: a name that isn't plain, a whole disk or a home folder.
pub(super) fn named(folder: &Path) -> Result<PathBuf, String> {
    if !full(&folder.to_string_lossy()) {
        return Err(
            "Name the folder by its full path on that computer. Nothing was done.".to_owned(),
        );
    }
    let parts = parts(folder);
    if parts.iter().any(|part| part == "." || part == "..") {
        return Err("Agents name paths without \"..\".".to_owned());
    }
    let too_wide = match below_drive(&parts) {
        [] => true,
        [top] | [top, _] => {
            let top = top.to_lowercase();
            top == DRIVES || HOMES.contains(&top.as_str())
        }
        _ => false,
    };
    if too_wide {
        return Err(format!(
            "Agents are never given {}, so the person wasn't asked. Name a folder inside it. Nothing \
was done.",
            shown(folder)
        ));
    }
    Ok(folder.to_path_buf())
}

/// Whether a folder there is, or is in, another one. Letter case never makes a difference, so that a
/// no can't be got around by spelling.
pub(super) fn inside(folder: &Path, root: &Path) -> bool {
    let (folder, root) = (parts(folder), parts(root));
    folder.len() >= root.len()
        && folder
            .iter()
            .zip(&root)
            .all(|(own, above)| own.to_lowercase() == above.to_lowercase())
}

/// The folder in a few words, from the home folder down.
pub(super) fn place_of(folder: &Path) -> String {
    let all = parts(folder);
    let words = match below_drive(&all) {
        [top, _, rest @ ..] if !rest.is_empty() && HOMES.contains(&top.to_lowercase().as_str()) => {
            rest
        }
        [top, rest @ ..] if !rest.is_empty() && top.to_lowercase() == DRIVES => rest,
        _ => &all[..],
    };
    words
        .iter()
        .map(|part| shown(Path::new(part)))
        .collect::<Vec<_>>()
        .join(" › ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_disks_and_home_folders_are_never_asked_about() {
        for path in [
            "/",
            "C:\\",
            "/Users",
            "/Users/ana",
            "/users/Ana/",
            "/home/ana",
            "C:\\Users\\ana",
            "/Volumes/Work",
            "/Users/ana/Budget/../..",
            "/Users/ana/./Budget",
            "Budget",
            "\\\\server\\share",
            "",
        ] {
            assert!(named(Path::new(path)).is_err(), "{path}");
        }
        for path in [
            "/Users/ana/Budget",
            "/Volumes/Work/Budget",
            "/srv",
            "C:\\Users\\ana\\Budget",
            "D:/Budget",
        ] {
            assert_eq!(named(Path::new(path)), Ok(PathBuf::from(path)));
        }
    }

    #[test]
    fn a_no_covers_what_is_in_the_folder_on_any_system() {
        let inside = |folder: &str, root: &str| inside(Path::new(folder), Path::new(root));
        assert!(inside("/Users/ana/Budget/2026", "/Users/ana/Budget"));
        assert!(inside("/users/ana/budget", "/Users/ana/Budget"));
        assert!(inside(
            "C:\\Users\\ana\\Budget\\2026",
            "C:/Users/ana/Budget"
        ));
        assert!(!inside("/Users/ana/Budget-old", "/Users/ana/Budget"));
        assert!(!inside("/Users/ana", "/Users/ana/Budget"));
    }

    #[test]
    fn a_place_reads_from_the_home_folder_down() {
        for (path, place) in [
            ("/Users/ana/Documents/Budget", "Documents › Budget"),
            ("C:\\Users\\ana\\Budget", "Budget"),
            ("/Volumes/Work/Budget", "Work › Budget"),
            ("D:\\Budget", "D: › Budget"),
            ("/srv/data", "srv › data"),
        ] {
            assert_eq!(place_of(Path::new(path)), place);
        }
    }
}

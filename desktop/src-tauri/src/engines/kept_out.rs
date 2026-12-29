//! What no engine may read, whichever agent runs in it and whatever the person allowed: other
//! browsers' profiles, Misty's own data and the other chats. The file tools close these too, but
//! an engine's own tools and what it runs don't go through them, so each engine is told.
//!
//! The folders with a person's keys for other programs (`~/.ssh`, `~/.aws`) are not here: what an
//! engine runs needs them, to push with git for one. The file tools do close those.
use std::path::{Path, PathBuf};

use super::SendRequest;
use crate::files::agent_authorize::inside;

/// Folders of Misty's data an engine never reads. A chat's own folder is in one of the last two.
const MISTY: [&str; 8] = [
    "data",
    "profiles",
    "sync",
    "files-index",
    "turn-snapshots",
    "threads",
    "chats",
    "runs",
];

/// More than this beside one open folder, and an engine isn't told about each.
const MOST_BESIDE: usize = 2_000;

/// Each place, when it can be there on this system.
pub(super) fn places() -> Vec<PathBuf> {
    let mut places = misty_core::files::secrets::browser_profiles();
    if let Some(misty) = misty_core::files::paths::misty_home_dir() {
        let misty = misty_core::files::resolve_real_path(&misty).unwrap_or(misty);
        places.extend(MISTY.map(|name| misty.join(name)));
    }
    // The settings each agent is started with, with its token for Misty's tools.
    let settings = misty_agents::engine::private_files::home();
    places.push(misty_core::files::resolve_real_path(&settings).unwrap_or(settings));
    places
}

/// The folders a run works in that are inside one of `places`: its chat's own folder.
pub(super) fn open_inside(req: &SendRequest, places: &[PathBuf]) -> Vec<PathBuf> {
    std::iter::once(req.workspace.clone())
        .chain(req.additional_dirs.iter().map(PathBuf::from))
        .map(|dir| misty_core::files::resolve_real_path(&dir).unwrap_or(dir))
        .filter(|dir| places.iter().any(|place| inside(dir, place)))
        .collect()
}

/// The places as rules can close them, which can't open a folder again inside a closed one: a place
/// that holds the run's folder is closed item by item.
pub(super) fn apart(req: &SendRequest) -> Result<Vec<PathBuf>, String> {
    let places = places();
    let open = open_inside(req, &places);
    let mut closed = Vec::new();
    for place in places {
        closed.extend(around(&place, &open)?);
    }
    Ok(closed)
}

/// What to close to close `root` but not the `open` folders inside it: `root` itself when it holds
/// none, or else everything in it that isn't on the way to one.
#[allow(
    clippy::disallowed_methods,
    reason = "lists the names in a folder that is closed to the agent, to close each one"
)]
pub(super) fn around(root: &Path, open: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    if !open.iter().any(|kept| inside(kept, root)) {
        return Ok(vec![root.to_path_buf()]);
    }
    let cannot = || {
        format!(
            "Misty couldn't check what is in \u{201c}{}\u{201d}, which is closed to this agent, so \
             it didn't start.",
            root.display()
        )
    };
    let (mut found, mut look) = (Vec::new(), vec![root.to_path_buf()]);
    while let Some(folder) = look.pop() {
        if open.iter().any(|kept| inside(&folder, kept)) {
            continue;
        }
        for entry in std::fs::read_dir(&folder).map_err(|_| cannot())? {
            let path = entry.map_err(|_| cannot())?.path();
            if open.iter().any(|kept| inside(kept, &path)) {
                look.push(path);
            } else {
                found.push(path);
            }
            if found.len() > MOST_BESIDE {
                return Err(cannot());
            }
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_closed_folder_that_holds_an_open_one_is_closed_around_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = misty_core::files::resolve_real_path(dir.path()).unwrap();
        for folder in ["shut/a/open/deep", "shut/a/beside", "shut/other"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("shut/note.txt"), "x").unwrap();
        let shut = root.join("shut");
        assert_eq!(
            around(&shut, &[shut.join("a/open")]).unwrap(),
            [
                shut.join("a/beside"),
                shut.join("note.txt"),
                shut.join("other")
            ]
        );
        assert_eq!(around(&shut, &[root.join("else")]).unwrap(), [shut.clone()]);
        assert!(around(&shut, std::slice::from_ref(&shut))
            .unwrap()
            .is_empty());
        assert!(around(&root.join("gone"), &[root.join("gone/open")]).is_err());
    }

    #[test]
    fn misty_s_data_and_other_browsers_are_kept_out_and_a_person_s_keys_are_not() {
        let places = places();
        let misty = misty_core::files::paths::misty_home_dir().unwrap();
        let misty = misty_core::files::resolve_real_path(&misty).unwrap_or(misty);
        for name in ["data", "profiles", "chats", "threads"] {
            assert!(places.contains(&misty.join(name)), "{name}");
        }
        assert!(places
            .iter()
            .any(|place| place.ends_with(".misty/shared/agent-config")));
        let home = dirs::home_dir().unwrap();
        assert!(places
            .iter()
            .any(|place| inside(place, &home) && !inside(place, &misty)));
        for keys in [".ssh", ".aws", "Library/Keychains"] {
            assert!(!places.iter().any(|place| inside(&home.join(keys), place)));
        }
    }
}

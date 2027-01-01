//! What no engine may read, whichever agent runs in it and whatever the person allowed: other
//! browsers' profiles, Misty's own data and the other chats. The file tools close these too, but
//! an engine's own tools and what it runs don't go through them, so each engine is told.
//!
//! The folders with a person's keys for other programs (`~/.ssh`, `~/.aws`) are not here: what an
//! engine runs needs them, to push with git for one. The file tools do close those.
#[cfg(test)]
pub(crate) use misty_agents::starts::kept_out::*;

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::files::agent_authorize::inside;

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

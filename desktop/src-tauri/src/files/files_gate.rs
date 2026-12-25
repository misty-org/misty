//! `gated` for the person's own windows: previews, picked files and the versions of a file. They open
//! what the rest of Misty may open, and never Misty's own folders.
use std::{ffi::OsString, fs::Metadata, io, path::Path};

use ::files::{
    disk::{walk::WalkFor, CheckedDir, CheckedFile as File},
    Access,
};

use super::gated;

pub(crate) fn parent(path: &Path, access: Access) -> io::Result<(CheckedDir, OsString)> {
    gated::parent_for(path, access, WalkFor::Files)
}

pub(crate) fn open_read(path: &Path) -> io::Result<File> {
    gated::open_read_for(path, WalkFor::Files)
}

pub(crate) fn stat(path: &Path) -> io::Result<Metadata> {
    let (folder, name) = parent(path, Access::Read)?;
    folder.metadata(&name)
}

/// A name for an item Misty is still making. It is hidden, and no one else's.
pub(crate) fn held_name() -> OsString {
    format!(".misty-{}.part", uuid::Uuid::new_v4().simple()).into()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::files::entry;

    #[test]
    fn a_place_the_person_has_not_opened_stays_closed() {
        let folder = Path::new("/usr/bin");
        assert!(stat(folder).is_err());
        assert!(entry::entry_for(folder).is_err());
        for who in [WalkFor::Files, WalkFor::Person] {
            assert!(gated::dir(folder, Access::Read, who).is_err());
        }
        // An agent's own gate answers here; the folders lent to it are checked per run, elsewhere.
        let secret = Path::new("/usr/bin/.env");
        assert!(gated::dir(secret, Access::Read, WalkFor::Agent).is_err());
        assert!(crate::files::agent_paths::admit_path(secret, Access::Read).is_err());
    }
}

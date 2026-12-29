//! Gives a file new bytes in one step or not at all: they are written beside it under a name only
//! Misty makes up, and then take its place. What doesn't get that far is cleared away.
use std::{ffi::OsStr, fs::Metadata, io};

use crate::files::disk::{place, Attributes, CheckedDir};

pub struct Staged<'a> {
    dir: &'a CheckedDir,
    held: &'a OsStr,
    landed: bool,
}

impl<'a> Staged<'a> {
    /// The bytes of a file that isn't there yet.
    pub fn new(
        dir: &'a CheckedDir,
        held: &'a OsStr,
        from: &mut dyn io::Read,
        permissions: Option<std::fs::Permissions>,
    ) -> io::Result<Self> {
        let mut to = dir.create_file(held)?;
        let staged = Self {
            dir,
            held,
            landed: false,
        };
        io::copy(from, &mut to)?;
        if let Some(permissions) = permissions {
            to.set_permissions(permissions)?;
        }
        to.sync_all()?;
        Ok(staged)
    }

    /// New bytes in a copy of the file `name`, which brings its tags and permissions along.
    pub fn over(
        dir: &'a CheckedDir,
        name: &OsStr,
        held: &'a OsStr,
        from: &mut dyn io::Read,
        now: &Metadata,
    ) -> io::Result<Self> {
        place::clone_or_copy_new(dir, name, dir, held)?;
        let staged = Self {
            dir,
            held,
            landed: false,
        };
        #[cfg(unix)]
        let mode = {
            use std::os::unix::fs::PermissionsExt;
            Some(now.permissions().mode())
        };
        #[cfg(not(unix))]
        let mode: Option<u32> = {
            let _ = now;
            None
        };
        let with = |mode: Option<u32>| Attributes {
            mode,
            ..Attributes::default()
        };
        dir.set_attributes(held, &with(mode.map(|mode| mode | 0o200)))?;
        let mut to = dir.open_write(held)?;
        to.set_len(0)?;
        io::copy(from, &mut to)?;
        dir.set_attributes(held, &with(mode))?;
        to.sync_all()?;
        Ok(staged)
    }

    /// Lands under a name that is still free.
    pub fn land_new(mut self, name: &OsStr) -> io::Result<()> {
        place::rename_new(self.dir, self.held, self.dir, name)?;
        self.landed = true;
        Ok(())
    }

    /// Takes the place of the file that has the name now.
    pub fn land_over(mut self, name: &OsStr) -> io::Result<()> {
        place::replace_with(self.dir, self.held, self.dir, name)?;
        self.landed = true;
        Ok(())
    }
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        if !self.landed {
            let _ = self.dir.remove_file(self.held);
        }
    }
}

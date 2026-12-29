//! Replacing one item with another, wherever Files does it. The old item steps aside under its own
//! name in a hidden folder beside it, the new one takes the name, and only then does the old one go
//! to the Trash. Every step is a rename that never covers anything, so whatever fails or stops, both
//! items are there: the old one goes back, or the next try goes on from where this one got to.
use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
};

use misty_core::files::{
    disk::{place, settle, walk::WalkFor, CheckedDir},
    Access,
};

use super::files_gate::holds;
use super::listing::io_text;

pub(crate) struct Swap<'a> {
    /// The item being replaced, as the person knows it.
    pub(crate) existing: &'a Path,
    pub(crate) target: &'a CheckedDir,
    pub(crate) name: &'a OsStr,
    pub(crate) from: &'a CheckedDir,
    pub(crate) held: &'a OsStr,
    pub(crate) aside: OsString,
    pub(crate) who: WalkFor,
}

/// The hidden folder the old item waits in. Nothing ever clears one that holds something.
pub(crate) fn aside_name(mark: &str) -> OsString {
    format!(".misty-{mark}.old").into()
}

fn add(error: io::Error, more: &str) -> io::Error {
    io::Error::other(format!("{} {more}", io_text(&error)))
}

impl Swap<'_> {
    fn waiting(&self) -> io::Result<Option<CheckedDir>> {
        if !holds(self.target, &self.aside)? {
            return Ok(None);
        }
        let aside = self.target.child(&self.aside, Access::Write)?;
        Ok(holds(&aside, self.name)?.then_some(aside))
    }

    /// Whether an earlier try set the old item aside and got no further than that.
    pub(crate) fn begun(&self) -> io::Result<bool> {
        self.waiting().map(|aside| aside.is_some())
    }

    fn landed(&self) -> io::Result<bool> {
        Ok(!holds(self.from, self.held)? && holds(self.target, self.name)?)
    }

    pub(crate) fn run(&self) -> io::Result<()> {
        self.run_if(&|_| Ok(()))
    }

    /// `run`, with the id the old item has in the Trash, for Undo.
    pub(crate) fn replace(&self) -> io::Result<String> {
        self.replace_if(&|_| Ok(()))
    }

    /// Asks once more about the old item when it has stepped aside, where nothing reaches it by its
    /// name any more. If the answer is no, it goes back and the new one doesn't land.
    pub(crate) fn run_if(&self, still: &dyn Fn(&CheckedDir) -> io::Result<()>) -> io::Result<()> {
        self.replace_if(still).map(drop)
    }

    fn replace_if(&self, still: &dyn Fn(&CheckedDir) -> io::Result<()>) -> io::Result<String> {
        let _whole = misty_core::files::disk::during_swap();
        let aside = match self.waiting()? {
            Some(aside) => aside,
            None => self.set_aside()?,
        };
        if !self.landed()? {
            if let Err(error) = still(&aside) {
                return Err(self.give_back(&aside, error));
            }
            if let Err(error) = place::rename_new(self.from, self.held, self.target, self.name) {
                return Err(self.give_back(&aside, error));
            }
        }
        let _ = settle::flush_folder(self.target);
        let why = match self.trash(&aside) {
            Ok(id) => return Ok(id),
            Err(why) => io::Error::other(why),
        };
        match place::rename_new(self.target, self.name, self.from, self.held) {
            Ok(()) => Err(self.give_back(&aside, why)),
            Err(_) => Err(add(why, &self.where_it_waits())),
        }
    }

    fn set_aside(&self) -> io::Result<CheckedDir> {
        if let Some(why) = super::trash::protected(self.existing) {
            return Err(io::Error::other(why));
        }
        if !holds(self.from, self.held)? {
            return Err(io::ErrorKind::NotFound.into());
        }
        match self.target.create_dir(&self.aside) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => {}
        }
        let aside = self.target.child(&self.aside, Access::Write)?;
        if let Err(error) = place::rename_new(self.target, self.name, &aside, self.name) {
            let _ = self.target.remove_dir(&self.aside);
            return Err(error);
        }
        Ok(aside)
    }

    fn trash(&self, aside: &CheckedDir) -> Result<String, String> {
        let id = super::trash::trash_from(&aside.path().join(self.name), self.existing, self.who)?;
        let _ = self.target.remove_dir(&self.aside);
        Ok(id)
    }

    fn where_it_waits(&self) -> String {
        format!(
            "The item that was there is in the hidden folder {}.",
            self.aside.to_string_lossy()
        )
    }

    /// Puts the old item back, and answers with the error that says why.
    fn give_back(&self, aside: &CheckedDir, why: io::Error) -> io::Error {
        match place::rename_keep_both(aside, self.name, self.target, self.name) {
            Ok(landed) => {
                let _ = self.target.remove_dir(&self.aside);
                if landed == self.name {
                    why
                } else {
                    let now = landed.to_string_lossy();
                    add(why, &format!("The item that was there is now {now}."))
                }
            }
            Err(_) => add(why, &self.where_it_waits()),
        }
    }

    /// Ends a swap that won't be tried again: the old item goes to the Trash if the new one has its
    /// name, and back to its place if not.
    pub(crate) fn abandon(&self) {
        let _whole = misty_core::files::disk::during_swap();
        let Ok(Some(aside)) = self.waiting() else {
            return;
        };
        if self.landed().unwrap_or(false) {
            let _ = self.trash(&aside);
        } else {
            self.give_back(&aside, io::ErrorKind::Interrupted.into());
        }
    }
}

#[cfg(all(test, unix))]
#[path = "swap_tests.rs"]
mod swap_tests;

//! What a file that is about to be replaced should still be. A device that opened a file here, and
//! now sends its new version, may not cover what someone else wrote to it since.
use std::{ffi::OsStr, io, path::Path};

use ::files::disk::CheckedDir;
use serde::{Deserialize, Serialize};

use crate::files::entry::millis;

const CODE: &str = "changed";
/// Every refusal of this kind ends with it, and that is how its code is known where only the words
/// are kept, as in a job's row.
const SINCE: &str = " after you opened it.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Expected {
    pub(super) size: u64,
    pub(super) modified_ms: i64,
}

/// The code that goes with an error's words, when it has one of its own.
pub(super) fn code_of(error: &str) -> Option<&'static str> {
    error.ends_with(SINCE).then_some(CODE)
}

fn words(name: &str, what: &str) -> String {
    let here = crate::server_api::device::computer_name();
    format!("{name} was {what} on {here}{SINCE}")
}

impl Expected {
    /// Looks at `held` in `folder`, which is the file the person knows as `name`.
    pub(super) fn check(&self, folder: &CheckedDir, held: &OsStr, name: &str) -> io::Result<()> {
        let meta = match folder.metadata(held) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(io::Error::other(words(name, "moved or deleted")))
            }
            Err(error) => return Err(error),
        };
        let same = meta.is_file()
            && meta.len() == self.size
            && millis(meta.modified()) == self.modified_ms;
        if same {
            Ok(())
        } else {
            Err(io::Error::other(words(name, "changed")))
        }
    }

    /// The same for a file that stepped aside, by its path there.
    pub(super) fn check_aside(&self, aside: &CheckedDir, name: &OsStr) -> io::Result<()> {
        self.check(aside, name, &Path::new(name).to_string_lossy())
    }
}

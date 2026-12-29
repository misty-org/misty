//! What a folder and its copy in the machine looked like after the last time, so that only what changed is copied.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[serde(rename = "f")]
    File,
    #[serde(rename = "l")]
    Link,
}

/// How a file looked. Both sides write it the same way, but each is compared only with itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    #[serde(rename = "k")]
    pub kind: Kind,
    #[serde(rename = "s", default)]
    pub size: u64,
    #[serde(rename = "m", default)]
    pub changed: i64,
    /// Whether it may be run.
    #[serde(rename = "x", default)]
    pub runs: bool,
    /// Where a link leads.
    #[serde(rename = "t", default, skip_serializing_if = "Option::is_none")]
    pub leads: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Both {
    /// On the owner's computer. Without it, the next time copies this side in again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub here: Option<Seen>,
    /// In the machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub there: Option<Seen>,
}

pub type Notes = BTreeMap<String, Both>;

/// Notes that can't be read are no notes: then everything is copied again.
pub fn read(path: &Path) -> Notes {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn write(path: &Path, notes: &Notes) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("new");
    std::fs::write(&new, serde_json::to_vec(notes)?)?;
    std::fs::rename(&new, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_come_back_as_they_were_and_broken_ones_are_none() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("sync/job.json");
        assert!(read(&path).is_empty());
        let seen = Seen {
            kind: Kind::File,
            size: 3,
            changed: 5,
            runs: true,
            leads: None,
        };
        let notes = Notes::from([(
            "src/a.rs".to_owned(),
            Both {
                here: Some(seen.clone()),
                there: Some(seen),
            },
        )]);
        write(&path, &notes).expect("written");
        assert_eq!(read(&path), notes);
        std::fs::write(&path, "{").expect("broken");
        assert!(read(&path).is_empty());
    }
}

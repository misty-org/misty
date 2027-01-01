//! Worktrees made while Claude Code works. Its own sandbox keeps `.git/worktrees` closed, apart from the worktrees the
//! session has as folders of its own, so an agent could change files in a new one and never commit there.
#![allow(
    clippy::disallowed_methods,
    reason = "looks up which of a repository's own worktrees are in the chat's folder, and opens no file of theirs"
)]

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// The worktrees that Claude Code was told of.
pub struct Worktrees {
    folder: PathBuf,
    told: Vec<PathBuf>,
}

impl Worktrees {
    pub fn of(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            told: Vec::new(),
        }
    }

    /// What Claude Code has to hear before its next step, when a worktree came or went since the last one. Each opens
    /// only that worktree's place in `.git/worktrees`. The rest of its settings stay as they are.
    pub fn news(&mut self) -> Option<Value> {
        let now = inside(&self.folder);
        if now == self.told {
            return None;
        }
        self.told = now;
        Some(json!({
            "subtype": "apply_flag_settings",
            "settings": { "permissions": { "additionalDirectories": self.told } },
        }))
    }
}

/// The worktrees of the repository at `folder` that are in `folder` themselves, where the agent may write anyway. One
/// that a link leads out of it isn't.
fn inside(folder: &Path) -> Vec<PathBuf> {
    let (Ok(folder), Ok(entries)) = (
        folder.canonicalize(),
        std::fs::read_dir(folder.join(".git/worktrees")),
    ) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter_map(|entry| {
            let link = std::fs::read_to_string(entry.path().join("gitdir")).ok()?;
            let checkout = Path::new(link.trim()).parent()?.canonicalize().ok()?;
            (checkout != folder && checkout.starts_with(&folder)).then_some(checkout)
        })
        .collect();
    found.sort();
    found
}

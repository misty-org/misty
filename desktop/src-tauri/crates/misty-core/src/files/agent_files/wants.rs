//! What a call is going to touch, known before any of it is done.
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::optional;
use crate::files::{agent_names::resolve, Access};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub path: PathBuf,
    pub access: Access,
    /// The call takes a folder with everything in it.
    pub whole: bool,
}

impl Want {
    pub fn one(path: impl Into<PathBuf>, access: Access) -> Self {
        Self {
            path: path.into(),
            access,
            whole: false,
        }
    }

    pub fn all_of(path: impl Into<PathBuf>, access: Access) -> Self {
        Self {
            whole: true,
            ..Self::one(path, access)
        }
    }

    /// Where it really is. What is moved or trashed is the item at the path: when that is a link,
    /// what it points to stays where it is.
    pub fn real(&self) -> Result<PathBuf, String> {
        match (self.path.parent(), self.path.file_name()) {
            (Some(folder), Some(name)) if self.whole && self.access == Access::Write => {
                Ok(resolve(folder)?.join(name))
            }
            _ => resolve(&self.path),
        }
    }
}

/// The paths a call names, and those it makes beside them. A call that doesn't say them says so
/// itself when it runs, and touches nothing.
pub fn wants(tool: &str, input: &Value) -> Vec<Want> {
    use Access::{Read, Write};
    let path = |key: &str| optional(input, key).map(PathBuf::from);
    let paths = || {
        input["paths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|path| path.as_str().map(str::trim))
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    };
    let beside = |path: &Path, name: &str| path.parent().map(|folder| folder.join(name));
    let to = path("to").map(|to| Want::one(to, Write));
    match tool {
        "files.search" | "files.search_content" => path("folder")
            .map(|folder| Want::one(folder, Read))
            .into_iter()
            .collect(),
        "files.write" | "files.edit" | "files.restore" | "files.create_folder" => path("path")
            .map(|path| Want::one(path, Write))
            .into_iter()
            .collect(),
        "files.rename" => {
            let path = path("path");
            let renamed = path
                .as_deref()
                .zip(input["name"].as_str())
                .filter(|(_, name)| !name.contains(['/', '\\', '\0']))
                .and_then(|(path, name)| beside(path, name.trim()));
            path.map(|path| Want::all_of(path, Write))
                .into_iter()
                .chain(renamed.map(|path| Want::one(path, Write)))
                .collect()
        }
        "files.move" => path("from")
            .map(|from| Want::all_of(from, Write))
            .into_iter()
            .chain(to)
            .collect(),
        "files.copy" => paths()
            .map(|path| Want::all_of(path, Read))
            .chain(to)
            .collect(),
        "files.trash" => path("path")
            .map(|path| Want::all_of(path, Write))
            .into_iter()
            .collect(),
        "files.tag" => paths().map(|path| Want::one(path, Write)).collect(),
        "files.zip" => {
            let made = paths()
                .next()
                .and_then(|first| beside(&first, "Archive.zip"))
                .map(|made| Want::one(made, Write));
            paths()
                .map(|path| Want::all_of(path, Read))
                .chain(to.or(made))
                .collect()
        }
        "files.extract" => {
            let path = path("path");
            let made = path
                .as_deref()
                .and_then(|archive| beside(archive, "Archive"))
                .map(|made| Want::one(made, Write));
            path.map(|path| Want::one(path, Read))
                .into_iter()
                .chain(to.or(made))
                .collect()
        }
        _ => path("path")
            .map(|path| Want::one(path, Read))
            .into_iter()
            .collect(),
    }
}

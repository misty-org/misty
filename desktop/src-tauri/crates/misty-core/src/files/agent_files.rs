//! What the agents' file tools do, once and for both programs that run them: Misty's background
//! program for the folder a run works in, and the app for a folder it asks the person about. A tool
//! names paths; `Find` turns each into the real place, or says why it stays closed. Everything is
//! then opened through the agents' gate, under the rule of the run it is done for, so a link put
//! there after the check leads nowhere.
use std::{
    io,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

use crate::files::Access;

mod change;
mod find;
mod open;
mod wants;

pub use change::{make_folders, may_leave, relocate};
pub use open::{read_bytes, read_text, READ_MOST};
pub use wants::{wants, Want};

/// The most paths one call may name.
const PATHS_MOST: usize = 200;

/// Says where a wanted path really is, once it may be used that way.
pub type Find<'a> = &'a dyn Fn(&Want) -> Result<PathBuf, String>;

/// Runs one of the tools that work the same in both programs. With `keep`, as for everything but a
/// Bot's own copy of a project, a file that is written has its earlier version kept first, and gets
/// the system's mark for one that came from somewhere else.
pub fn run(tool: &str, input: &Value, find: Find<'_>, keep: bool) -> Result<Value, String> {
    let at = |key: &str, access: Access| find(&Want::one(text(input, key)?, access));
    match tool {
        "files.list" => open::list(&at("path", Access::Read)?),
        "files.info" => open::info(&at("path", Access::Read)?),
        "files.stat" => open::stat(&at("path", Access::Read)?),
        "files.read" => open::read(&at("path", Access::Read)?),
        "files.search" => find::search(&at("folder", Access::Read)?, input),
        "files.glob" => find::glob(&at("path", Access::Read)?, input),
        "files.grep" => find::grep(&at("path", Access::Read)?, input),
        "files.search_content" => find::search_content(&at("folder", Access::Read)?, input),
        "files.write" => open::write(&at("path", Access::Write)?, input, keep),
        "files.edit" => open::edit(&at("path", Access::Write)?, input, keep),
        "files.create_folder" => change::create_folder(&at("path", Access::Write)?),
        "files.rename" => change::rename(input, find),
        "files.move" => change::move_one(input, find),
        "files.copy" => change::copy(input, find),
        "files.zip" => change::zip(input, find),
        "files.extract" => change::extract(input, find),
        _ => Err(format!("There is no tool named {tool}.")),
    }
}

pub fn text<'a>(input: &'a Value, key: &str) -> Result<&'a str, String> {
    optional(input, key).ok_or_else(|| format!("Say {key}."))
}

pub fn optional<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

pub fn path_list(input: &Value, key: &str) -> Result<Vec<String>, String> {
    let paths: Vec<String> = input[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|path| path.as_str().map(str::trim).filter(|path| !path.is_empty()))
        .map(str::to_owned)
        .collect();
    if paths.is_empty() {
        return Err(format!("Say which {key}."));
    }
    if paths.len() > PATHS_MOST {
        return Err(format!("Name at most {PATHS_MOST} paths in one call."));
    }
    Ok(paths)
}

pub fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// What went wrong with one item, in words that say which one.
pub fn failed(path: &Path, error: &io::Error) -> String {
    let name = display_name(path);
    match error.kind() {
        io::ErrorKind::NotFound => format!("{name} isn't there."),
        io::ErrorKind::NotADirectory => format!("{name} isn't a folder."),
        _ => format!("{name}: {error}"),
    }
}

pub fn failure(path: &str, error: impl std::fmt::Display) -> Value {
    json!({ "path": path, "error": error.to_string() })
}

/// A call that did nothing at all is one that failed.
pub fn all_failed(done: &[Value], failures: &[Value]) -> Result<(), String> {
    if !done.is_empty() || failures.is_empty() {
        return Ok(());
    }
    Err(failures
        .iter()
        .filter_map(|failure| failure["error"].as_str())
        .collect::<Vec<_>>()
        .join(" "))
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(all(test, unix))]
#[path = "agent_files_tests.rs"]
mod tests;

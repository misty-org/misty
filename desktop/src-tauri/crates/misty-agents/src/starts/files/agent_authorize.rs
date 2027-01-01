//! The one check every agent's file tool passes, for every path it names, after the disk gate's
//! own: the path is spelled without `..`; it resolves, through every link, to where the agent is
//! allowed (inside a folder lent to it with the access it needs, its own chat's folder or the one its
//! run works in, and not in one the person closed to it; `agent_ask.rs` asks them first about any
//! other); a write never touches the files that tell agents how to work (`misty_core::files::agent_names`,
//! alongside the secrets and `.git` the disk gate already closes); and the decision, allowed or
//! not, is written to `agent_file_audit` before the tool answers. A tool call runs on one blocking thread, so the
//! caller travels with it there (`within`), and every `admit` on that thread is checked against it, as
//! is every folder and file the tool then opens.

pub use misty_core::files::agent_names::{inside, shown};
use misty_core::files::Access;
use std::path::Path;

pub fn doing(access: Access) -> &'static str {
    match access {
        Access::Read => "read",
        Access::Write => "change",
    }
}

pub fn closed_text(folder: &Path, access: Access) -> String {
    format!(
        "The person said you may not {} files in {}, so they aren't asked again. Work without them. \
Nothing was done.",
        doing(access),
        shown(folder)
    )
}

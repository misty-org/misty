//! What an agent may do at a path: its own chat's folder, the one its run works in, the folders the person gave it, the ones
//! they closed to it, and the ones they let one run use. The answer nearest to the item counts.
pub(crate) use misty_agents::starts::files::agent_reach::*;
use std::path::Path;

use misty_core::files::Access;

use super::agent_authorize::inside;

pub(crate) fn allow_once(run: &str, agent: &str, root: &Path, access: Access) {
    once().push(Once {
        run: run.to_owned(),
        agent: agent.to_owned(),
        root: root.to_path_buf(),
        access,
    });
}

pub(crate) fn end_once(run: &str) {
    once().retain(|kept| kept.run != run);
}

/// Takes back what an agent's runs may still use of a folder, when the person takes back its answer.
pub(crate) fn forget_once(agent: &str, root: &Path) {
    once().retain(|kept| kept.agent != agent || !inside(&kept.root, root));
}

#[cfg(all(test, unix))]
#[path = "agent_reach_tests.rs"]
mod tests;

pub(crate) mod branches;
pub(crate) mod clones;
pub(crate) mod commands;
pub(crate) mod commit_actions;
pub(crate) mod conflicts;
pub(crate) mod discover;
pub(crate) mod forge;
pub(crate) mod git;
pub(crate) mod issue_trackers;
mod new_project;
mod project_checkout;
pub(crate) mod publish;
pub(crate) use misty_core::project::git_address as remote;
pub(crate) mod source_control;
pub(crate) mod worker_checkout;
pub(crate) mod worktree;
pub(crate) mod write_guard;

#[cfg(test)]
mod tests;

pub(crate) fn restore(db: misty_core::storage::store::Store) {
    std::thread::spawn(move || {
        clones::allow_all(&db);
        worktree::tidy(&db);
    });
}

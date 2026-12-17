pub(crate) mod branches;
pub(crate) mod clones;
pub(crate) mod commands;
pub(crate) mod commit_actions;
pub(crate) mod conflicts;
pub(crate) mod discover;
pub(crate) mod forge;
pub(crate) mod git;
pub(crate) mod issue_trackers;
pub(crate) mod lock;
pub(crate) mod pr_watch;
mod project_checkout;
pub(crate) mod publish;
pub(crate) mod remote;
pub(crate) mod review;
pub(crate) mod source_control;
pub(crate) mod threads;
pub(crate) mod stack;
pub(crate) mod worktree;
pub(crate) mod worker_checkout;
pub(crate) mod write_guard;

#[cfg(test)]
mod tests;

pub(crate) fn restore(db: storage::store::Store) {
    std::thread::spawn(move || {
        clones::allow_all(&db);
        worktree::tidy(&db);
    });
}

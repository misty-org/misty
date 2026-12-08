pub(crate) mod clones;
pub(crate) mod commands;
pub(crate) mod forge;
pub(crate) mod git;
pub(crate) mod lock;
pub(crate) mod remote;
pub(crate) mod worktree;

#[cfg(test)]
mod tests;

pub(crate) fn restore(db: storage::store::Store) {
    std::thread::spawn(move || {
        clones::allow_all(&db);
        worktree::tidy(&db);
    });
}

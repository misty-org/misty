// Git for checkouts Misty makes and looks after. The project crate runs it.
use std::path::Path;

pub(crate) use misty_core::project::git::{Run, CLONE, NO_GIT};

#[derive(Clone, Debug)]
pub(crate) struct Git(misty_core::project::git::Git);

impl Git {
    pub(crate) fn find() -> Option<Self> {
        let path = crate::engines::resolve::cli_search_path();
        misty_core::project::git::Git::find_in(path).ok().map(Self)
    }

    #[cfg(test)]
    pub(crate) fn program(&self) -> &Path {
        self.0.program()
    }

    // Ephemeral checkouts must not inherit URL rewrites, filters or credential
    // helpers from the user's other repositories.
    pub(super) fn isolated(self) -> Self {
        Self(self.0.isolated())
    }

    pub(crate) fn plain(&self) -> Run<'_> {
        self.in_dir(&std::env::temp_dir())
    }

    pub(crate) fn in_dir(&self, dir: &Path) -> Run<'_> {
        self.0.in_dir(dir).with_repo_programs()
    }
}

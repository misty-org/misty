//! What one agent's tool may open on this thread, on top of what is closed to every agent. It is asked
//! about the place that was really opened, so a link or another folder put there after the path was
//! checked gives nothing away.
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use super::under;
use crate::{real_path, Access};

/// Why a real path is closed to the agent, when it is.
pub type Shut = Rc<dyn Fn(&Path, Access) -> Option<&'static str>>;

#[derive(Clone)]
pub struct AgentRule {
    /// The folder Misty gave the agent's own chat, among Misty's data.
    pub own: Option<PathBuf>,
    pub shut: Option<Shut>,
}

const NONE: AgentRule = AgentRule {
    own: None,
    shut: None,
};

thread_local! {
    static RULE: RefCell<AgentRule> = const { RefCell::new(NONE) };
}

struct Restore(AgentRule);

impl Drop for Restore {
    fn drop(&mut self) {
        let before = std::mem::replace(&mut self.0, NONE);
        RULE.with(|rule| rule.replace(before));
    }
}

pub fn with_agent_rule<T>(rule: AgentRule, work: impl FnOnce() -> T) -> T {
    let _restore = Restore(RULE.with(|held| held.replace(rule)));
    work()
}

/// Runs `work` where only what is closed to every agent counts. Finding out what the person's
/// answers are about opens folders too.
pub fn without_agent_shut<T>(work: impl FnOnce() -> T) -> T {
    let own = RULE.with(|rule| rule.borrow().own.clone());
    with_agent_rule(AgentRule { own, shut: None }, work)
}

pub(super) fn is_own(real: &Path) -> bool {
    RULE.with(|rule| {
        rule.borrow()
            .own
            .as_deref()
            .is_some_and(|own| under(real, own))
    })
}

/// Whether a path is inside the folder of the chat that this thread works for.
pub fn in_agents_own(path: &Path) -> bool {
    real_path::resolve(path).is_ok_and(|real| is_own(&real))
}

pub(super) fn shut(real: &Path, access: Access) -> Option<&'static str> {
    let shut = RULE.with(|rule| rule.borrow().shut.clone())?;
    without_agent_shut(|| shut(real, access))
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::symlink;

    use super::super::{walk, CheckedDir};
    use super::*;

    fn only(folder: &Path) -> AgentRule {
        let folder = folder.to_path_buf();
        AgentRule {
            own: None,
            shut: Some(Rc::new(move |path, _| {
                (!path.starts_with(&folder)).then_some("Not yours.")
            })),
        }
    }

    #[test]
    fn a_link_put_there_after_the_check_leads_nowhere() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let (given, other) = (root.join("given"), root.join("other"));
        for folder in [&given, &other] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join("a.txt"), "a").unwrap();
        }
        symlink(&other, given.join("sub")).unwrap();
        with_agent_rule(only(&given), || {
            assert!(CheckedDir::open_for_agent(&given, Access::Write).is_ok());
            assert!(CheckedDir::open_for_agent(&given.join("sub"), Access::Read).is_err());
            assert!(
                CheckedDir::open_parent_for_agent(&given.join("sub/a.txt"), Access::Read).is_err()
            );
            // The folder a given one is in isn't open, but the given one is, by its name.
            assert!(CheckedDir::open_for_agent(&root, Access::Read).is_err());
            assert!(CheckedDir::open_parent_for_agent(&given, Access::Read).is_ok());
        });
        assert!(CheckedDir::open_for_agent(&other, Access::Read).is_ok());
    }

    #[test]
    fn a_walk_goes_past_what_the_rule_closes() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        for folder in ["open", "closed"] {
            std::fs::create_dir(root.join(folder)).unwrap();
            std::fs::write(root.join(folder).join("a.txt"), "a").unwrap();
        }
        let shut = root.join("closed");
        let rule = AgentRule {
            own: None,
            shut: Some(Rc::new(move |path, _| {
                path.starts_with(&shut).then_some("Closed.")
            })),
        };
        let mut seen = Vec::new();
        with_agent_rule(rule, || {
            walk::walk(&root, Access::Read, walk::WalkFor::Agent, &mut |step| {
                seen.push(step.relative.to_path_buf());
                Ok(walk::WalkFlow::Continue)
            })
            .unwrap();
        });
        seen.sort();
        assert_eq!(seen, [Path::new("open"), Path::new("open/a.txt")]);
    }
}

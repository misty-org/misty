//! Ends the programs a locked command left behind.

use std::collections::HashSet;
use std::time::{Duration, Instant};

/// A program that keeps starting itself again is chased for this long.
const LONGEST: Duration = Duration::from_secs(5);
/// On a busy computer something always ends while it is looked at. When none of the command's was seen for this long,
/// it is taken to be somebody else's.
const QUIET: Duration = Duration::from_millis(250);

pub(crate) enum Whose {
    TheCommands,
    Others,
    /// It ended since the list was made. It may have started another one first.
    Gone,
}

/// Ends every running program that is the command's, until a whole look at what is running finds none. False when some
/// were too quick.
pub(crate) fn end_all(
    everything: impl Fn() -> Vec<libc::pid_t>,
    whose: impl Fn(libc::pid_t) -> Whose,
) -> bool {
    let until = Instant::now() + LONGEST;
    let mut last_seen = Instant::now();
    // What needs no second look. The system gives no number out again in this short time.
    let mut others = HashSet::new();
    // A program that ended stays on the list for as long as its parent doesn't ask about it.
    let mut gone = HashSet::new();
    loop {
        let mut running = everything();
        // The newest first: one that starts itself again is among them.
        running.sort_unstable_by(|one, other| other.cmp(one));
        let (mut none, mut gone_now) = (true, HashSet::new());
        for pid in running {
            if pid <= 1 || others.contains(&pid) {
                continue;
            }
            match whose(pid) {
                Whose::Others => {
                    others.insert(pid);
                }
                Whose::Gone => {
                    none &= gone.contains(&pid);
                    gone_now.insert(pid);
                }
                Whose::TheCommands => {
                    none = false;
                    last_seen = Instant::now();
                    // SAFETY: it was the command's a moment ago, and that is something no program can leave.
                    unsafe {
                        libc::kill(pid, libc::SIGKILL);
                    }
                }
            }
        }
        if none || last_seen.elapsed() >= QUIET {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        gone = gone_now;
        std::thread::yield_now();
    }
}

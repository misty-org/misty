//! Who is at the other end when a command comes from no chat. Only the person may use Misty that way, from a terminal of
//! their own, so this looks at the process that asks: which program it is, and every program that started it. All of it
//! comes from the system and nothing from what the process says. What can't be told is refused.

#![cfg_attr(not(unix), allow(dead_code))]

use crate::host::terminal::ipc::LocalStream;

/// Given out only by `check`.
#[derive(Debug)]
pub(crate) struct Person(());

/// What a person types commands in.
const SHELLS: [&str; 12] = [
    "sh", "bash", "zsh", "fish", "nu", "dash", "ksh", "tcsh", "csh", "pwsh", "elvish", "xonsh",
];
/// Starts the shell of a new window.
const LOGIN: &str = "login";

/// Programs that only show a terminal. One with agents of its own, which type there too, isn't among them.
const TERMINALS: [&str; 24] = [
    "Terminal",
    "iTerm2",
    "ghostty",
    "kitty",
    "alacritty",
    "wezterm-gui",
    "rio",
    "gnome-terminal-server",
    "kgx",
    "ptyxis",
    "ptyxis-agent",
    "konsole",
    "yakuake",
    "xterm",
    "uxterm",
    "foot",
    "tilix",
    "xfce4-terminal",
    "mate-terminal",
    "lxterminal",
    "qterminal",
    "urxvt",
    "urxvtd",
    "st",
];

/// What the system says about the process that asks.
#[derive(Debug, Clone)]
struct Asker {
    /// It is Misty's own command.
    is_misty: bool,
    is_sandboxed: bool,
    /// It has a terminal and is what runs in front there.
    in_front: bool,
    /// The programs that started it, the nearest first, without the system's first process. None for one that can't
    /// be read.
    above: Vec<Option<String>>,
    /// The line goes up to the system's first process.
    whole: bool,
}

const ELSEWHERE: &str = "Misty can't tell that it is you who typed this, so nothing was done. Run it in a window of this computer's own terminal program, directly in the shell. It doesn't work in a script, in tmux, over SSH, in an editor's terminal or in one of Misty's, because agents type there too.";

pub(super) fn is_terminal(name: &str) -> bool {
    TERMINALS.contains(&name) || name.starts_with("iTermServer")
}

fn is_shell(name: &str) -> bool {
    SHELLS.contains(&name) || name == LOGIN
}

/// Programs that start others for somebody else, so what they started may not be the person's.
pub(super) fn acts_for_others(name: &str) -> bool {
    let name = name.to_lowercase();
    is_shell(&name)
        || name.starts_with("misty")
        || [
            "node",
            "bun",
            "deno",
            "python",
            "ruby",
            "perl",
            "osascript",
            "sshd",
            "tmux",
            "screen",
        ]
        .iter()
        .any(|one| name.starts_with(one))
        || crate::host::terminal::detect::identify_agent(&name).is_some()
}

fn judge(asker: &Asker) -> Result<(), &'static str> {
    if !asker.is_misty {
        return Err("Only the command `misty` can be used this way.");
    }
    if asker.is_sandboxed {
        return Err("A command that runs inside a sandbox can't use Misty as you.");
    }
    if !asker.in_front || !asker.whole {
        return Err(ELSEWHERE);
    }
    let started_in = asker
        .above
        .iter()
        .position(|name| !name.as_deref().is_some_and(is_shell));
    let Some(window) = started_in else {
        return Err(ELSEWHERE);
    };
    let is_window = asker.above[window].as_deref().is_some_and(is_terminal);
    // Without a shell between them, the window was opened only for this command.
    if window == 0 || !is_window {
        return Err(ELSEWHERE);
    }
    let opened_by = &asker.above[window + 1..];
    let fine = if cfg!(target_os = "macos") {
        // The system itself opens a person's programs. A terminal's helper is opened by the terminal.
        opened_by
            .iter()
            .all(|name| name.as_deref().is_some_and(is_terminal))
    } else {
        opened_by
            .iter()
            .all(|name| name.as_deref().is_some_and(|name| !acts_for_others(name)))
    };
    if fine {
        Ok(())
    } else {
        Err(ELSEWHERE)
    }
}

#[cfg(unix)]
pub(super) fn is_sandboxed(pid: u32) -> bool {
    system::is_sandboxed(pid)
}

/// Makes sure the person themselves asks.
#[cfg(unix)]
pub(crate) fn check(stream: &LocalStream) -> Result<Person, String> {
    use crate::host::remote::peer::{self, PeerPolicy};
    use crate::host::sign_in::guard::{parent_of, program_of};

    /// A longer line than this isn't a person's.
    const MOST: usize = 24;

    let policy = PeerPolicy::for_this_program()?;
    let peer = peer::check(stream, &policy)?;
    let pid = peer.pid.ok_or(ELSEWHERE)?;
    let exe = misty_core::files::fs::canonicalize(&peer.exe).unwrap_or(peer.exe);
    let mut above = Vec::new();
    let mut whole = false;
    let mut at = pid;
    while above.len() < MOST {
        match parent_of(at) {
            Some(0 | 1) => {
                whole = true;
                break;
            }
            Some(parent) => at = parent,
            None => break,
        }
        let program = program_of(at);
        let name = program.as_ref().and_then(|program| program.file_name());
        above.push(name.map(|name| name.to_string_lossy().into_owned()));
    }
    let asker = Asker {
        is_misty: exe == policy.agents_exe,
        is_sandboxed: system::is_sandboxed(pid),
        in_front: system::is_in_front(pid),
        above,
        whole,
    };
    match judge(&asker) {
        Ok(()) => Ok(Person(())),
        Err(why) => {
            tracing::info!(
                event = "host.command.not_the_person",
                ?asker,
                "refused a command from outside a chat"
            );
            Err(why.to_owned())
        }
    }
}

/// Windows doesn't say who started a program in a way that can be trusted.
#[cfg(not(unix))]
pub(crate) fn check(_stream: &LocalStream) -> Result<Person, String> {
    Err("On Windows, Misty can't tell yet whether you typed this or an agent did. Use the app, or ask an agent in a chat.".to_owned())
}

#[cfg(target_os = "macos")]
mod system {
    // The system's own library has this, and browsers use it, but no header declares it.
    extern "C" {
        fn sandbox_check(
            pid: libc::pid_t,
            operation: *const libc::c_char,
            kind: libc::c_int,
            ...
        ) -> libc::c_int;
    }

    pub(super) fn is_sandboxed(pid: u32) -> bool {
        // SAFETY: without an operation it only says whether the process has a sandbox.
        unsafe { sandbox_check(pid as libc::pid_t, std::ptr::null(), 0) != 0 }
    }

    pub(super) fn is_in_front(pid: u32) -> bool {
        // SAFETY: the struct is plain numbers, for which zero is a value.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: the call writes at most `size` bytes into the live struct.
        let read = unsafe {
            libc::proc_pidinfo(
                pid as libc::c_int,
                libc::PROC_PIDTBSDINFO,
                0,
                (&raw mut info).cast(),
                size,
            )
        };
        read == size && info.e_tdev != u32::MAX && info.e_tpgid == info.pbi_pgid
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod system {
    use misty_core::files::fs;

    /// Misty's own lock on a command sets both of these, and neither is set for what a person starts.
    pub(super) fn limits_in(status: &str) -> bool {
        let none = |name: &str| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .is_some_and(|value| value.trim() == "0")
        };
        !(none("NoNewPrivs:") && none("Seccomp:"))
    }

    /// `pid (name) state ppid pgrp session tty_nr tpgid`, and the name may hold spaces and brackets.
    pub(super) fn front_in(stat: &str) -> bool {
        let Some((_, rest)) = stat.rsplit_once(')') else {
            return false;
        };
        let fields: Vec<&str> = rest.split_whitespace().collect();
        match (fields.get(2), fields.get(4), fields.get(5)) {
            (Some(group), Some(tty), Some(front)) => *tty != "0" && group == front,
            _ => false,
        }
    }

    pub(super) fn is_sandboxed(pid: u32) -> bool {
        fs::read_to_string(format!("/proc/{pid}/status")).map_or(true, |status| limits_in(&status))
    }

    pub(super) fn is_in_front(pid: u32) -> bool {
        fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| front_in(&stat))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn what_the_system_wrote_is_read_as_it_is() {
            assert!(front_in("12 (a) b) S 10 12 10 34816 12 4194304"));
            assert!(!front_in("12 (misty) S 10 12 10 34816 10 4194304"));
            assert!(!front_in("12 (misty) S 10 12 10 0 -1 4194304"));
            assert!(!limits_in("Name:\tx\nNoNewPrivs:\t0\nSeccomp:\t0\n"));
            assert!(limits_in("NoNewPrivs:\t1\nSeccomp:\t0\n"));
            assert!(limits_in("NoNewPrivs:\t0\nSeccomp:\t2\n"));
            assert!(limits_in(""));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(above: &[&str]) -> Asker {
        Asker {
            is_misty: true,
            is_sandboxed: false,
            in_front: true,
            above: above.iter().map(|name| Some((*name).to_owned())).collect(),
            whole: true,
        }
    }

    #[test]
    fn a_person_in_a_terminal_window_is_told() {
        for above in [
            &["zsh", "login", "Terminal"][..],
            &["fish", "bash", "login", "ghostty"],
            &["zsh", "iTermServer-3.5.0", "iTerm2"],
            &["zsh", "kitty"],
        ] {
            assert!(judge(&from(above)).is_ok(), "{above:?}");
        }
    }

    #[test]
    fn whatever_may_be_an_agent_is_refused() {
        for above in [
            &["zsh", "claude", "zsh", "login", "Terminal"][..],
            &["bash", "node", "zsh", "login", "Terminal"],
            &["zsh", "misty-agents"],
            &["zsh", "misty-agents", "misty-desktop"],
            &["zsh", "tmux"],
            &["zsh", "sshd"],
            &["zsh", "Cursor Helper", "Cursor"],
            &["zsh", "make", "zsh", "login", "Terminal"],
            // It gave itself the name of a terminal.
            &["zsh", "ghostty", "claude", "zsh", "login", "Terminal"],
            &["zsh", "ghostty", "zsh", "login", "Terminal"],
            // A window opened only to run it.
            &["Terminal"],
            // It left the program that started it.
            &["zsh"],
            &[],
        ] {
            assert!(judge(&from(above)).is_err(), "{above:?}");
        }
    }

    #[test]
    fn one_missing_sign_is_enough_to_refuse() {
        let person = from(&["zsh", "login", "Terminal"]);
        assert!(judge(&person).is_ok());
        for asker in [
            Asker {
                is_misty: false,
                ..person.clone()
            },
            Asker {
                is_sandboxed: true,
                ..person.clone()
            },
            Asker {
                in_front: false,
                ..person.clone()
            },
            Asker {
                whole: false,
                ..person.clone()
            },
            Asker {
                above: vec![Some("zsh".to_owned()), None, Some("Terminal".to_owned())],
                ..person.clone()
            },
        ] {
            assert!(judge(&asker).is_err(), "{asker:?}");
        }
    }
}

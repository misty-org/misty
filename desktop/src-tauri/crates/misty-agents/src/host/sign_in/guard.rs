use std::io::IsTerminal as _;
use std::path::{Path, PathBuf};

const MOST_ANCESTORS: usize = 64;
const HOST: &str = "misty-agents";
const APP: &str = "misty-desktop";

struct Asker {
    in_a_run: bool,
    from_misty: bool,
    on_a_terminal: bool,
}

/// Agents must never add a computer to an account or widen what it allows, so these commands work
/// only for a person outside Misty.
pub(super) fn check(without_terminal: bool) -> Result<(), String> {
    let set = |name: &str| std::env::var_os(name).is_some();
    judge(
        &Asker {
            in_a_run: set(crate::host::api::SOCKET_ENV) || set(crate::host::api::TOKEN_ENV),
            from_misty: std::env::var_os("TERM_PROGRAM").is_some_and(|name| name == "Misty")
                || started_by_misty(std::process::id()),
            on_a_terminal: std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        },
        without_terminal,
    )
}

fn judge(asker: &Asker, without_terminal: bool) -> Result<(), String> {
    if asker.in_a_run {
        return Err("an agent's run can't use this command; run it yourself in a terminal".into());
    }
    if asker.from_misty {
        return Err(
            "this command doesn't work inside Misty; run it in this computer's own terminal".into(),
        );
    }
    if !asker.on_a_terminal && !without_terminal {
        return Err(
            "this command needs a terminal; add --without-terminal to run it anyway".into(),
        );
    }
    Ok(())
}

/// Whether one of Misty's own programs started this process.
pub(crate) fn started_by_misty(pid: u32) -> bool {
    started_by(pid, &[HOST, APP])
}

/// Whether the host started this process, as it does an agent's commands and Misty's terminals.
pub(crate) fn started_by_host(pid: u32) -> bool {
    started_by(pid, &[HOST])
}

fn started_by(pid: u32, programs: &[&str]) -> bool {
    let own = std::env::current_exe().ok();
    descends(pid, parent_of, |pid| {
        program_of(pid).is_some_and(|exe| is_one_of(&exe, own.as_deref(), programs))
    })
}

fn is_one_of(exe: &Path, own: Option<&Path>, programs: &[&str]) -> bool {
    Some(exe) == own
        || exe
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| programs.iter().any(|program| name.starts_with(program)))
}

/// Looks at the first process too: in a container it can be Misty.
fn descends(pid: u32, parent_of: impl Fn(u32) -> Option<u32>, misty: impl Fn(u32) -> bool) -> bool {
    std::iter::successors(parent_of(pid), |pid| parent_of(*pid))
        .take_while(|pid| *pid > 0)
        .take(MOST_ANCESTORS)
        .any(misty)
}

/// The short answer, because the long one isn't given for programs of the system, such as `login` under every new window
/// of Terminal. Whatever started those would never be looked at.
#[cfg(target_os = "macos")]
pub(crate) fn parent_of(pid: u32) -> Option<u32> {
    let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdshortinfo>() as libc::c_int;
    // SAFETY: the call writes at most `size` bytes into the live struct.
    let read = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDT_SHORTBSDINFO,
            0,
            &mut info as *mut _ as *mut libc::c_void,
            size,
        )
    };
    (read == size).then_some(info.pbsi_ppid)
}

#[cfg(target_os = "macos")]
pub(crate) fn program_of(pid: u32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt as _;
    let mut buffer = vec![0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the call writes at most the length given into the live buffer.
    let length = unsafe {
        libc::proc_pidpath(
            pid as i32,
            buffer.as_mut_ptr() as *mut libc::c_void,
            buffer.len() as u32,
        )
    };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    buffer.truncate(length);
    Some(std::ffi::OsString::from_vec(buffer).into())
}

#[cfg(target_os = "linux")]
pub(crate) fn parent_of(pid: u32) -> Option<u32> {
    parent_in_stat(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// The name in `pid (name) state ppid` may hold spaces and brackets.
#[cfg(any(target_os = "linux", test))]
fn parent_in_stat(stat: &str) -> Option<u32> {
    let (_, rest) = stat.rsplit_once(')')?;
    rest.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(target_os = "linux")]
pub(crate) fn program_of(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(crate) fn parent_of(_pid: u32) -> Option<u32> {
    None
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(crate) fn program_of(_pid: u32) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERSON: Asker = Asker {
        in_a_run: false,
        from_misty: false,
        on_a_terminal: true,
    };

    #[test]
    fn a_person_at_a_terminal_may() {
        assert!(judge(&PERSON, false).is_ok());
    }

    #[test]
    fn an_agents_run_is_refused_even_with_the_flag() {
        for asker in [
            Asker {
                in_a_run: true,
                ..PERSON
            },
            Asker {
                from_misty: true,
                ..PERSON
            },
        ] {
            assert!(judge(&asker, false).is_err());
            assert!(judge(&asker, true).is_err());
        }
    }

    #[test]
    fn without_a_terminal_the_flag_is_needed() {
        let script = Asker {
            on_a_terminal: false,
            ..PERSON
        };
        assert!(judge(&script, false).is_err());
        assert!(judge(&script, true).is_ok());
    }

    #[test]
    fn misty_is_found_among_the_programs_that_started_a_process() {
        let parent = |pid: u32| match pid {
            40 => Some(30),
            30 => Some(20),
            20 => Some(1),
            _ => None,
        };
        assert!(descends(40, parent, |pid| pid == 20));
        assert!(!descends(40, parent, |pid| pid == 40));
        assert!(descends(40, parent, |pid| pid == 1));
        assert!(!descends(40, |_| Some(0), |_| true));
        assert!(!descends(7, Some, |_| false));
        let misty = |exe: &str| is_one_of(Path::new(exe), None, &[HOST, APP]);
        assert!(misty("/opt/misty/misty-agents"));
        assert!(misty("/x/misty-agents (deleted)"));
        assert!(misty("/usr/bin/misty-desktop"));
        assert!(!misty("/bin/zsh"));
        assert!(!is_one_of(
            Path::new("/usr/bin/misty-desktop"),
            None,
            &[HOST]
        ));
    }

    #[test]
    fn the_parent_is_read_past_any_program_name() {
        assert_eq!(parent_in_stat("12 (a) b) S 34 12 12 0"), Some(34));
        assert_eq!(parent_in_stat("nonsense"), None);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn this_process_has_a_parent_and_a_program() {
        assert!(parent_of(std::process::id()).is_some());
        assert!(program_of(std::process::id()).is_some());
    }
}

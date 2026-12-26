//! Chromium's copies of the app. At each start it copies the whole app into
//! `/var/folders/…/X/<bundle id>.code_sign_clone/code_sign_clone.XXXXXX`, so macOS can still check
//! the running app's signature after an update replaces it. A normal quit removes the copy (see
//! `misty_cef_helper`), but a crash or a kill leaves it, and each one can hold a whole old build.

use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const COPY: &str = "code_sign_clone";

/// A copy, and when it was made.
#[derive(Clone, Debug, PartialEq)]
struct Copy {
    path: PathBuf,
    made: SystemTime,
}

/// Removes the copies no running Misty can be using, away from the main thread.
pub(crate) fn remove_stale() {
    std::thread::spawn(|| {
        let Some(folder) = bundle_id().and_then(|id| copies_folder(&id)) else {
            return;
        };
        // List the copies first. A Misty that starts in between has none in this list to lose.
        let copies = copies_in(&folder);
        if copies.is_empty() {
            return;
        }
        let Some(started) = running_since() else {
            return;
        };
        for copy in stale(copies, &started) {
            if let Err(error) = std::fs::remove_dir_all(&copy.path) {
                // The quitting Misty's own clean-up may get there first.
                if error.kind() != std::io::ErrorKind::NotFound {
                    eprintln!("Could not remove an old copy of Misty: {error}");
                }
            }
        }
    });
}

/// Chromium makes a program's copy just after the program starts, so a copy older than every
/// running Misty belongs to none of them. Nothing says whose a newer copy is, so those stay.
fn stale(copies: Vec<Copy>, started: &[SystemTime]) -> Vec<Copy> {
    copies
        .into_iter()
        .filter(|copy| started.iter().all(|start| copy.made < *start))
        .collect()
}

/// Only real folders with the exact name Chromium gives them.
fn copies_in(folder: &Path) -> Vec<Copy> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| is_copy_name(&entry.file_name()))
        .filter_map(|entry| {
            // Doesn't follow a link.
            let details = entry.metadata().ok().filter(|details| details.is_dir())?;
            Some(Copy {
                path: entry.path(),
                made: details.created().ok()?,
            })
        })
        .collect()
}

fn is_copy_name(name: &OsStr) -> bool {
    name.to_str()
        .and_then(|name| name.strip_prefix(COPY)?.strip_prefix('.'))
        .is_some_and(|end| {
            end.len() == 6
                && end
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        })
}

fn bundle_id() -> Option<String> {
    objc2_foundation::NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|id| id.to_string())
        .filter(|id| !id.is_empty() && !id.contains('/'))
}

/// `X` sits beside the person's own temporary folder. `TMPDIR` can be changed, so ask macOS.
fn copies_folder(bundle_id: &str) -> Option<PathBuf> {
    let mut buffer = [0u8; libc::PATH_MAX as usize];
    // SAFETY: writes at most the buffer's length, with a zero at the end.
    let length = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
        )
    };
    if length == 0 || length > buffer.len() {
        return None;
    }
    let temporary = Path::new(OsStr::from_bytes(
        CStr::from_bytes_until_nul(&buffer).ok()?.to_bytes(),
    ));
    Some(
        temporary
            .parent()?
            .join("X")
            .join(format!("{bundle_id}.{COPY}")),
    )
}

/// When each running copy of this program started, this one included. Matched by the name macOS
/// keeps for the process, because a rebuild or an update replaces the file it started from.
/// `None` if this process isn't found, as the list can't be trusted then.
fn running_since() -> Option<Vec<SystemTime>> {
    let program = std::env::current_exe().ok()?;
    let program = program.file_name()?.as_bytes();
    let own = std::process::id() as libc::pid_t;
    let mut found_own = false;
    let mut started = Vec::new();
    for pid in process_ids()? {
        let Some(info) = process_info(pid) else {
            continue;
        };
        let name = info.pbi_name.map(|byte| byte as u8);
        let name = name.split(|byte| *byte == 0).next().unwrap_or_default();
        // macOS cuts a long name short.
        if name.is_empty() || name != &program[..program.len().min(info.pbi_name.len() - 1)] {
            continue;
        }
        found_own |= pid == own;
        started.push(
            UNIX_EPOCH
                + Duration::from_secs(info.pbi_start_tvsec)
                + Duration::from_micros(info.pbi_start_tvusec),
        );
    }
    found_own.then_some(started)
}

fn process_ids() -> Option<Vec<libc::pid_t>> {
    // SAFETY: with no buffer this only counts. The second call gets the buffer's real size.
    unsafe {
        let count = libc::proc_listallpids(std::ptr::null_mut(), 0);
        let mut ids = vec![0; usize::try_from(count).ok()? * 2 + 64];
        let size = libc::c_int::try_from(std::mem::size_of_val(ids.as_slice())).ok()?;
        let count = usize::try_from(libc::proc_listallpids(ids.as_mut_ptr().cast(), size)).ok()?;
        // A full list may have left some out.
        if count == 0 || count >= ids.len() {
            return None;
        }
        ids.truncate(count);
        Some(ids)
    }
}

fn process_info(pid: libc::pid_t) -> Option<libc::proc_bsdinfo> {
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: a plain struct of numbers, filled in only up to its own size.
    unsafe {
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        let written = libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            std::ptr::from_mut(&mut info).cast(),
            size,
        );
        (written == size).then_some(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn copy(name: &str, made: u64) -> Copy {
        Copy {
            path: name.into(),
            made: at(made),
        }
    }

    #[test]
    fn only_copies_older_than_every_running_misty_are_stale() {
        let copies = vec![copy("crashed", 10), copy("in use", 21), copy("own", 31)];
        // One Misty has run since 20, and this one started at 30.
        assert_eq!(
            stale(copies.clone(), &[at(30), at(20)]),
            [copy("crashed", 10)]
        );
        // Once the other is gone, so is the reason to keep its copy.
        assert_eq!(
            stale(copies, &[at(30)]),
            [copy("crashed", 10), copy("in use", 21)]
        );
        // A copy made the moment a Misty started may be that one's.
        assert_eq!(stale(vec![copy("same", 30)], &[at(30)]), []);
    }

    #[test]
    fn only_chromiums_own_folders_count_as_copies() {
        let folder = tempfile::tempdir().unwrap();
        let add = |name: &str| std::fs::create_dir(folder.path().join(name)).unwrap();
        add("code_sign_clone.a_B-9z");
        add("code_sign_clone.toolong");
        add("code_sign_clone.a b c1");
        add("code_sign_cloneXabcdef");
        add("notes");
        std::fs::write(folder.path().join("code_sign_clone.afile1"), "").unwrap();
        std::os::unix::fs::symlink(
            folder.path().join("notes"),
            folder.path().join("code_sign_clone.alink1"),
        )
        .unwrap();
        let found: Vec<_> = copies_in(folder.path())
            .into_iter()
            .map(|copy| copy.path)
            .collect();
        assert_eq!(found, [folder.path().join("code_sign_clone.a_B-9z")]);
        assert!(copies_in(&folder.path().join("missing")).is_empty());
    }

    #[test]
    fn each_bundle_id_has_a_folder_of_its_own() {
        let folder = copies_folder("com.example.app").unwrap();
        assert!(folder.starts_with("/var/folders"));
        assert!(folder.ends_with("X/com.example.app.code_sign_clone"));
    }

    #[test]
    fn this_process_counts_as_running() {
        let started = running_since().unwrap();
        assert!(started.iter().all(|start| *start <= SystemTime::now()));
    }
}

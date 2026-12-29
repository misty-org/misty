use std::path::{Path, PathBuf};

use misty_core::protocol::HostError;

use crate::host::terminal::worktree::WorktreeCommand;

pub(crate) struct Confined {
    #[cfg(target_os = "macos")]
    roots: Vec<PathBuf>,
    root: PathBuf,
    pub(crate) path: PathBuf,
}

#[cfg(target_os = "macos")]
const WRITES: &str = r#"
(version 1)
(allow default)
(deny file-write*)
(allow file-write*
  (literal "/dev/null") (literal "/dev/zero") (literal "/dev/tty") (literal "/dev/dtracehelper")
  (subpath "/dev/fd"))
"#;

#[cfg(target_os = "macos")]
pub(crate) fn profile(writable: usize) -> String {
    let mut profile = WRITES.to_owned();
    for index in 0..writable {
        profile.push_str(&format!(
            "(allow file-write* (subpath (param \"WRITE{index}\")))\n"
        ));
    }
    profile
}

impl Confined {
    pub(crate) fn new(path: &Path, writable: &[PathBuf]) -> Result<Self, HostError> {
        let path = super::place(path);
        let roots: Vec<PathBuf> = writable.iter().map(|root| super::place(root)).collect();
        let root = roots
            .iter()
            .filter(|root| path.starts_with(root) && path != **root)
            .min_by_key(|root| root.components().count())
            .cloned()
            .ok_or_else(|| {
                super::denied(format!(
                    "{} isn't in a folder this run may change",
                    path.display()
                ))
            })?;
        Ok(Self {
            #[cfg(target_os = "macos")]
            roots,
            root,
            path,
        })
    }

    pub(crate) fn for_git(&self) -> PathBuf {
        plain(&self.path)
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "checks that the worktree Git made is still where the run was allowed to put it"
    )]
    pub(crate) fn still_inside(&self) -> bool {
        std::fs::canonicalize(&self.path).is_ok_and(|found| found == self.path)
    }

    #[cfg(target_os = "macos")]
    fn command(&self, command: &WorktreeCommand) -> std::process::Command {
        let names: Vec<String> = (0..self.roots.len())
            .map(|index| format!("WRITE{index}"))
            .collect();
        let defines: Vec<(&str, &Path)> = names
            .iter()
            .zip(&self.roots)
            .map(|(name, root)| (name.as_str(), root.as_path()))
            .collect();
        let mut child = std::process::Command::new(misty_core::files::sandbox::macos::SANDBOX_EXEC);
        child
            .args(misty_core::files::sandbox::macos::arguments(
                &profile(self.roots.len()),
                &defines,
            ))
            .arg(&command.program);
        crate::host::terminal::platform::configure_background_command(&mut child);
        crate::host::terminal::noninteractive_process::harden_git(&mut child);
        child
    }

    #[cfg(not(target_os = "macos"))]
    fn command(&self, command: &WorktreeCommand) -> std::process::Command {
        crate::host::terminal::noninteractive_process::command(&command.program)
    }

    pub(crate) fn run(&self, command: &WorktreeCommand) -> Result<(), String> {
        let output = self
            .command(command)
            .env("LC_ALL", "C")
            .args(&command.args)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|error| error.to_string())?;
        if output.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let message = if stderr.is_empty() { stdout } else { stderr };
        Err(if message.is_empty() {
            format!("{} failed with status {}", command.program, output.status)
        } else {
            message
        })
    }

    pub(crate) fn pin(&self, make: bool) -> Result<Pin, HostError> {
        Pin::new(&self.root, &self.path, make)
    }
}

#[cfg(windows)]
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

#[cfg(not(windows))]
fn plain(path: &Path) -> PathBuf {
    path.to_path_buf()
}

#[cfg(not(windows))]
pub(crate) struct Pin;

#[cfg(not(windows))]
impl Pin {
    fn new(_root: &Path, _path: &Path, _make: bool) -> Result<Self, HostError> {
        Ok(Self)
    }

    pub(crate) fn undo(self) {}
}

#[cfg(windows)]
#[allow(
    clippy::disallowed_types,
    reason = "holds each folder down to a new worktree open so none of them can be moved or swapped for a link while Git works"
)]
pub(crate) struct Pin {
    held: Vec<std::fs::File>,
    made: Option<PathBuf>,
}

#[cfg(windows)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "opens and makes only the folders between a writable grant and the worktree it asked for, refusing links"
)]
impl Pin {
    fn new(root: &Path, path: &Path, make: bool) -> Result<Self, HostError> {
        use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
        const SHARE_READ_WRITE: u32 = 0x1 | 0x2;
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const REPARSE_POINT: u32 = 0x400;
        let hold = |at: &Path| -> Result<std::fs::File, HostError> {
            let held = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(SHARE_READ_WRITE)
                .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
                .open(at)
                .map_err(|error| super::failed(error.to_string()))?;
            let plain_folder = held
                .metadata()
                .is_ok_and(|kind| kind.is_dir() && kind.file_attributes() & REPARSE_POINT == 0);
            if plain_folder {
                Ok(held)
            } else {
                Err(super::denied(format!(
                    "{} isn't a plain folder",
                    at.display()
                )))
            }
        };
        let rest = path
            .strip_prefix(root)
            .map_err(|_| super::denied("that place isn't in the folder it was checked against"))?;
        let parts: Vec<_> = rest.components().collect();
        let mut pin = Self {
            held: vec![hold(root)?],
            made: None,
        };
        let mut at = root.to_path_buf();
        for (index, part) in parts.iter().enumerate() {
            let last = index + 1 == parts.len();
            if last && !make {
                break;
            }
            at.push(part);
            match std::fs::create_dir(&at) {
                Ok(()) if last => pin.made = Some(at.clone()),
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && !last => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    return Err(super::denied(format!("{} is already there", at.display())))
                }
                Err(error) => return Err(super::failed(error.to_string())),
            }
            pin.held.push(hold(&at)?);
        }
        Ok(pin)
    }

    pub(crate) fn undo(mut self) {
        if let Some(made) = self.made.take() {
            self.held.pop();
            let _ = std::fs::remove_dir(made);
        }
    }
}

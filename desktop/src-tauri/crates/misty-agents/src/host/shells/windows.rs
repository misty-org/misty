use misty_core::files::secrets::{is_secret_file, is_secret_folder};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};

use misty_core::files::sandbox::{
    environment_block, pipe, spawn, system_variables, Access, Container, Job, JobLimits, Launch,
};
use sha2::{Digest, Sha256};

use super::{daemon, tools, ShellOutcome, ShellRequest};

const MAX_SCANNED_ENTRIES: usize = 200_000;

#[derive(Default)]
struct Scanned {
    closed: Vec<PathBuf>,
    git_folders: Vec<PathBuf>,
}

fn scan(root: &Path) -> Scanned {
    let mut found = Scanned::default();
    let mut queue = vec![root.to_path_buf()];
    let mut seen = 0;
    while let Some(folder) = queue.pop() {
        for entry in misty_core::files::fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
        {
            seen += 1;
            if seen > MAX_SCANNED_ENTRIES {
                return found;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if is_secret_folder(&name) {
                    found.closed.push(path);
                } else if name.eq_ignore_ascii_case(".git") {
                    found.git_folders.push(path);
                } else {
                    queue.push(path);
                }
            } else if is_secret_file(&name) {
                found.closed.push(path);
            }
        }
    }
    found
}

fn quote_argument(argument: &str) -> String {
    let mut quoted = String::with_capacity(argument.len() + 2);
    quoted.push('"');
    let mut backslashes = 0;
    for character in argument.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            other => {
                quoted.extend(std::iter::repeat_n('\\', backslashes));
                quoted.push(other);
                backslashes = 0;
            }
        }
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes * 2));
    quoted.push('"');
    quoted
}

struct Started {
    _process: misty_core::files::sandbox::Process,
    job: Job,
    container: Container,
    folder: Option<PathBuf>,
}

// SAFETY: the job, process and container handles may be used and closed from any thread.
unsafe impl Send for Started {}

impl daemon::Running for Started {
    fn pid(&self) -> Option<u32> {
        None
    }

    fn end(self: Box<Self>) {
        self.job.terminate();
        if let Some(root) = &self.folder {
            let _ = self.container.forget(root);
        }
    }
}

fn start(
    tools_program: &Path,
    workspace: &Path,
    folder: Option<(PathBuf, bool)>,
) -> Result<daemon::Started, String> {
    let digest = Sha256::digest(workspace.to_string_lossy().as_bytes());
    let container = Container::open(&format!("misty.shell.{}", &hex::encode(digest)[..32]))?;
    container.grant(workspace, Access::Inside)?;
    let tools = tools::ready(tools_program)?;
    container.grant(&tools.folder, Access::ReadExecute)?;
    if let Some((root, writable)) = &folder {
        let access = if *writable {
            Access::AddEdit
        } else {
            Access::ReadExecute
        };
        container.grant(root, access)?;
        let scanned = scan(root);
        for path in &scanned.closed {
            container.limit(path, None)?;
        }
        for path in &scanned.git_folders {
            container.limit(path, Some(Access::ReadExecute))?;
        }
    }
    let job = Job::new(&JobLimits {
        process_memory: 2 * 1024 * 1024 * 1024,
        process_cpu: Duration::from_secs(600),
        processes: 64,
    })?;
    let temp = workspace.join(".tmp");
    let mut variables = system_variables();
    for name in ["TEMP", "TMP", "USERPROFILE", "HOME"] {
        let value = if name.starts_with('T') {
            temp.as_os_str()
        } else {
            workspace.as_os_str()
        };
        variables.push((OsStr::new(name).to_owned(), value.to_owned()));
    }
    variables.push((
        OsStr::new("PATH").to_owned(),
        tools.folder.as_os_str().to_owned(),
    ));
    variables.push((
        OsStr::new("PATHEXT").to_owned(),
        OsStr::new(".EXE").to_owned(),
    ));
    let (child_input, input) = pipe().map_err(|_| "shell_start_failed".to_owned())?;
    let (output, child_output) = pipe().map_err(|_| "shell_start_failed".to_owned())?;
    let errors = misty_core::files::fs::null_device().map_err(|_| "shell_start_failed".to_owned())?;
    let mut line = std::ffi::OsString::from(quote_argument(&tools.program.to_string_lossy()));
    line.push(" shell");
    let process = spawn(&Launch {
        application: &tools.program,
        command_line: &line,
        environment: &environment_block(variables),
        directory: workspace,
        stdin: Some(&child_input),
        stdout: &child_output,
        stderr: &errors,
        container: &container,
        capabilities: &[],
        job: &job,
    })?;
    drop(child_input);
    drop(child_output);
    Ok((
        Box::new(Started {
            _process: process,
            job,
            container,
            folder: folder.map(|(root, _)| root),
        }),
        Box::new(input),
        Box::new(output),
    ))
}

pub(super) async fn run(
    tools_program: &Path,
    workspace: &Path,
    request: &ShellRequest,
    timeout: Duration,
    stop: Arc<AtomicBool>,
) -> Result<ShellOutcome, String> {
    let folder = request
        .folder
        .as_ref()
        .map(|folder| (folder.root.clone(), folder.writable));
    let (link, _) = daemon::get(workspace, folder.clone(), || {
        start(tools_program, workspace, folder)
    })?;
    let finished = daemon::run(link, request.command.clone(), timeout, stop).await?;
    if finished.interrupted {
        daemon::end(workspace);
    }
    Ok(ShellOutcome {
        exit_code: finished.exit_code,
        stdout: finished.stdout,
        stderr: finished.stderr,
        timed_out: finished.timed_out,
        truncated: finished.truncated,
        shared_folder: None,
    })
}

#[cfg(test)]
mod tests {
    use super::quote_argument;

    #[test]
    fn quoting_follows_the_windows_rules() {
        for (argument, quoted) in [
            ("echo hi", r#""echo hi""#),
            (r#"echo "hi""#, r#""echo \"hi\"""#),
            (r"C:\a b\", r#""C:\a b\\""#),
            (r#"a\"b"#, r#""a\\\"b""#),
        ] {
            assert_eq!(quote_argument(argument), quoted);
        }
    }
}

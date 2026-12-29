use std::{
    path::Path,
    process::Stdio,
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};

use misty_core::files::sandbox::seatbelt::{
    folder_rules, running_processes, BASE_PROFILE, EXTRA_PROCESSES, MAX_INHERITED_FILES,
    SECRET_FILES,
};

use super::{
    daemon, exit_watcher::ExitWatcher, process_tree::Tree, tools, workspace, ShellOutcome,
    ShellRequest,
};

fn mark_changed_files(root: &Path, since: std::time::SystemTime) {
    use std::fs;
    let mut queue = vec![root.to_path_buf()];
    let mut seen = 0;
    while let Some(folder) = queue.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_MARKED_ENTRIES {
                return;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                queue.push(entry.path());
            } else if kind.is_file()
                && entry
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .is_ok_and(|modified| modified >= since)
            {
                workspace::mark_from_agent(&entry.path());
            }
        }
    }
}

const MAX_MARKED_ENTRIES: usize = 200_000;

struct Started {
    child: std::process::Child,
    watcher: Option<ExitWatcher>,
}

impl daemon::Running for Started {
    fn pid(&self) -> Option<u32> {
        Some(self.child.id())
    }

    fn end(mut self: Box<Self>) {
        // SAFETY: the daemon leads its own process group; this only signals that group.
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL);
        }
        let _ = self.child.wait();
        drop(self.watcher.take());
    }
}

fn start(
    tools_program: &Path,
    workspace: &Path,
    folder: Option<&Path>,
    writable: bool,
) -> Result<daemon::Started, String> {
    use std::os::unix::process::CommandExt;
    let max_processes = running_processes() + EXTRA_PROCESSES;
    let tools = tools::ready(tools_program)?;
    let mut profile = BASE_PROFILE.to_owned();
    let mut defines: Vec<(&str, &Path)> = Vec::new();
    if folder.is_some() {
        profile.push_str(&folder_rules("FOLDER", writable));
    }
    profile.push_str(SECRET_FILES);
    if let Some(root) = folder {
        defines.push(("FOLDER", root));
    }
    defines.push(("WORKSPACE", workspace));
    defines.push(("TOOLS", &tools.folder));
    defines.push(("TOOL", &tools.program));
    let mut command = std::process::Command::new(misty_core::files::sandbox::macos::SANDBOX_EXEC);
    command
        .args(misty_core::files::sandbox::macos::arguments(&profile, &defines))
        .arg(&tools.program)
        .arg("shell")
        .current_dir(workspace)
        .env_clear()
        .env("PATH", &tools.folder)
        .env("HOME", workspace)
        .env("TMPDIR", workspace.join(".tmp"))
        .env("LANG", "en_US.UTF-8")
        .env("TERM", "dumb")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    // SAFETY: only fcntl, getrlimit and setrlimit run between fork and exec.
    unsafe {
        command.pre_exec(move || {
            let mut open_limit: libc::rlimit = std::mem::zeroed();
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut open_limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            for file in 3..open_limit.rlim_cur.min(MAX_INHERITED_FILES) as libc::c_int {
                libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            misty_core::files::sandbox::macos::set_limits(&[
                (libc::RLIMIT_CPU, 600),
                (libc::RLIMIT_FSIZE, 1024 * 1024 * 1024),
                (libc::RLIMIT_NOFILE, 1024),
                (libc::RLIMIT_CORE, 0),
                (libc::RLIMIT_NPROC, max_processes),
            ])
        });
    }
    let mut child = command
        .spawn()
        .map_err(|_| "shell_start_failed".to_owned())?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        Box::new(Started {
            child,
            watcher: None,
        })
        .end_now();
        return Err("shell_start_failed".to_owned());
    };
    let watcher = ExitWatcher::start(child.id() as i32).ok();
    if watcher.is_none() {
        Box::new(Started { child, watcher }).end_now();
        return Err("shell_start_failed".to_owned());
    }
    Ok((
        Box::new(Started { child, watcher }),
        Box::new(input),
        Box::new(output),
    ))
}

impl Started {
    fn end_now(self: Box<Self>) {
        daemon::Running::end(self);
    }
}

pub(super) async fn run(
    tools_program: &Path,
    workspace: &Path,
    request: &ShellRequest,
    timeout: Duration,
    stop: Arc<AtomicBool>,
) -> Result<ShellOutcome, String> {
    let started_at = std::time::SystemTime::now() - Duration::from_secs(2);
    let folder = match &request.folder {
        Some(folder) => Some((
            std::fs::canonicalize(&folder.root)
                .map_err(|_| "shell_folder_unavailable".to_owned())?,
            folder.writable,
        )),
        None => None,
    };
    let (link, pid) = daemon::get(workspace, folder.clone(), || {
        start(
            tools_program,
            workspace,
            folder.as_ref().map(|(root, _)| root.as_path()),
            folder.as_ref().is_some_and(|(_, writable)| *writable),
        )
    })?;
    let tree = Tree::watch(pid);
    let finished = daemon::run(link, request.command.clone(), timeout, stop).await?;
    if finished.interrupted {
        tree.kill_all();
        daemon::end(workspace);
    } else {
        tree.release();
    }
    if let Some((root, _)) = folder {
        let _ = tokio::task::spawn_blocking(move || mark_changed_files(&root, started_at)).await;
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

//! Misty's one worker: `misty-agents worker`, started the first time something needs it and kept for
//! the session, confined with no files of the person's and no network. Every page or document Misty
//! reads is a channel of its own to it (`agents_link`). If the worker stops, Misty starts a fresh one
//! at once. A read that runs past its time ends the worker the same way, since a parser stuck in a
//! loop can't be stopped in place.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use misty_core::protocol::worker::{ChannelReader, ChannelWriter, Link, Priority, Service};

#[cfg(windows)]
const SUFFIX: &str = ".exe";
#[cfg(not(windows))]
const SUFFIX: &str = "";

const PROGRAM: &str = "misty-agents";

#[allow(
    clippy::disallowed_methods,
    reason = "Misty's own programs sit beside its executable, outside any granted folder"
)]
fn beside(folder: &Path) -> Option<PathBuf> {
    let program = folder.join(format!("{PROGRAM}{SUFFIX}"));
    std::fs::metadata(&program)
        .ok()
        .filter(|metadata| metadata.is_file())
        .map(|_| program)
}

#[allow(
    clippy::disallowed_methods,
    reason = "resolves Misty's own executable, which no grant covers"
)]
fn executable_folder() -> Option<PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let executable = std::env::current_exe().ok()?;
            let executable = std::fs::canonicalize(&executable).unwrap_or(executable);
            executable.parent().map(Path::to_path_buf)
        })
        .clone()
}

pub(crate) fn program() -> Result<PathBuf, String> {
    let missing = || "Misty's worker isn't installed with this copy of Misty.".to_owned();
    let folder = executable_folder().ok_or_else(missing)?;
    beside(&folder)
        .or_else(|| {
            folder
                .file_name()
                .filter(|name| *name == "deps")
                .and_then(|_| folder.parent())
                .and_then(beside)
        })
        .or_else(|| development_build(&folder).and_then(|build| beside(&build)))
        .ok_or_else(missing)
}

fn development_build(folder: &Path) -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let apps = folder.ancestors().nth(3)?;
    (apps.file_name()? == "misty-dev-apps").then(|| apps.parent().map(Path::to_path_buf))?
}

struct Running {
    link: Arc<Link>,
    process: platform::Process,
}

static CURRENT: Mutex<Option<Running>> = Mutex::new(None);
static STOPPING: AtomicBool = AtomicBool::new(false);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn started() -> Result<Running, String> {
    let program = program()?;
    let (process, input, output) = platform::start(&program)?;
    let link = Link::new(input, output, || {
        if !STOPPING.load(Ordering::SeqCst) {
            let _ = std::thread::Builder::new()
                .name("worker restart".into())
                .spawn(|| {
                    let _ = link();
                });
        }
    })
    .map_err(|_| "Misty's worker didn't start.".to_owned())?;
    Ok(Running { link, process })
}

fn link() -> Result<Arc<Link>, String> {
    let mut current = lock(&CURRENT);
    if let Some(running) = current.as_ref().filter(|running| running.link.alive()) {
        return Ok(running.link.clone());
    }
    if let Some(old) = current.take() {
        old.link.stop();
        old.process.end();
    }
    let running = started()?;
    let link = running.link.clone();
    *current = Some(running);
    Ok(link)
}

pub(crate) fn open(
    service: Service,
    priority: Priority,
) -> Result<(ChannelReader, ChannelWriter), String> {
    link()?
        .open(service, priority)
        .map_err(|_| "Misty's worker stopped before it finished.".to_owned())
}

pub(crate) fn restart() {
    if let Some(old) = lock(&CURRENT).take() {
        old.link.stop();
        old.process.end();
    }
}

pub(crate) fn shutdown() {
    STOPPING.store(true, Ordering::SeqCst);
    restart();
}

pub(crate) async fn exchange(
    service: Service,
    priority: Priority,
    input: Vec<u8>,
    most_answer: usize,
    time: std::time::Duration,
) -> Result<Vec<u8>, String> {
    let work = tokio::task::spawn_blocking(move || {
        use std::io::{Read, Write};
        let (reader, mut writer) = open(service, priority)?;
        writer
            .write_all(&input)
            .and_then(|_| writer.finish())
            .map_err(|_| "Misty's worker stopped before it finished.".to_owned())?;
        let mut answer = Vec::new();
        reader
            .take(most_answer as u64 + 1)
            .read_to_end(&mut answer)
            .map_err(|_| "Misty's worker stopped before it finished.".to_owned())?;
        drop(writer);
        if answer.len() > most_answer {
            return Err("The worker's answer is over its limit.".to_owned());
        }
        Ok(answer)
    });
    match tokio::time::timeout(time, work).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(_)) => Err("Misty's worker stopped before it finished.".to_owned()),
        Err(_) => {
            restart();
            Err("Reading it took too long, so Misty stopped it.".to_owned())
        }
    }
}

pub(crate) async fn read_document(input: Vec<u8>) -> Result<Vec<u8>, String> {
    exchange(
        Service::ReadDocument,
        Priority::Normal,
        input,
        misty_agents::documents::MAX_RESPONSE_BYTES,
        std::time::Duration::from_secs(120),
    )
    .await
}

#[cfg(target_os = "macos")]
mod platform {
    use std::path::Path;
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

    const PROFILE: &str = r#"
(version 1)
(deny default)
(allow process-exec (literal (param "TOOL")))
(allow file-read* (literal (param "TOOL"))
  (subpath "/System/Library") (subpath "/usr/lib")
  (subpath "/System/Volumes/Preboot/Cryptexes/OS/System/Library")
  (subpath "/System/Volumes/Preboot/Cryptexes/OS/usr/lib")
  (subpath "/usr/share") (subpath "/private/var/db/timezone") (literal "/private/etc/localtime")
  (literal "/") (literal "/dev/null") (literal "/dev/random") (literal "/dev/urandom"))
(allow mach-lookup (global-name "com.apple.cfprefsd.daemon") (global-name "com.apple.cfprefsd.agent"))
(allow sysctl-read)
(allow file-read-metadata)
"#;

    pub(super) struct Process(Child);

    impl Process {
        pub(super) fn end(mut self) {
            // SAFETY: the worker leads its own process group; this only signals that group.
            unsafe {
                libc::kill(-(self.0.id() as i32), libc::SIGKILL);
            }
            let _ = self.0.wait();
        }
    }

    pub(super) fn start(program: &Path) -> Result<(Process, ChildStdin, ChildStdout), String> {
        use std::os::unix::process::CommandExt;
        let mut command = Command::new(misty_core::files::sandbox::macos::SANDBOX_EXEC);
        command
            .args(misty_core::files::sandbox::macos::arguments(
                PROFILE,
                &[("TOOL", program)],
            ))
            .arg(program)
            .arg("worker")
            .env_clear()
            .env("LANG", "C")
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .process_group(0);
        // SAFETY: only setrlimit runs between fork and exec.
        unsafe {
            command.pre_exec(|| {
                misty_core::files::sandbox::macos::set_limits(&[
                    (libc::RLIMIT_FSIZE, 0),
                    (libc::RLIMIT_NOFILE, 256),
                    (libc::RLIMIT_CORE, 0),
                ])
            });
        }
        let mut child = command
            .spawn()
            .map_err(|_| "Misty's worker didn't start.".to_owned())?;
        match (child.stdin.take(), child.stdout.take()) {
            (Some(input), Some(output)) => Ok((Process(child), input, output)),
            _ => {
                Process(child).end();
                Err("Misty's worker didn't start.".to_owned())
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::OsStr;
    use std::fs::File;
    use std::path::Path;
    use std::time::Duration;

    use misty_core::files::sandbox::{
        environment_block, pipe, spawn, system_variables, Access, Container, Job, JobLimits, Launch,
    };

    const CONTAINER: &str = "Misty.Worker";

    pub(super) struct Process {
        _process: misty_core::files::sandbox::Process,
        job: Job,
        _folder: tempfile::TempDir,
    }

    impl Process {
        pub(super) fn end(self) {
            self.job.terminate();
        }
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "copies Misty's own worker from beside its executable into its container's folder"
    )]
    fn stage(program: &Path, folder: &Path) -> Result<std::path::PathBuf, String> {
        let staged = folder.join("misty-agents.exe");
        std::fs::copy(program, &staged).map_err(|_| "Misty's worker didn't start.".to_owned())?;
        Ok(staged)
    }

    pub(super) fn start(program: &Path) -> Result<(Process, File, File), String> {
        let container = Container::open(CONTAINER)?;
        let folder = tempfile::Builder::new()
            .prefix("misty-worker-")
            .tempdir()
            .map_err(|_| "Misty's worker didn't start.".to_owned())?;
        container.grant(folder.path(), Access::ReadExecute)?;
        let executable = stage(program, folder.path())?;
        let (child_input, input) = pipe().map_err(|_| "Misty's worker didn't start.".to_owned())?;
        let (output, child_output) =
            pipe().map_err(|_| "Misty's worker didn't start.".to_owned())?;
        let errors = misty_core::files::fs::null_device()
            .map_err(|_| "Misty's worker didn't start.".to_owned())?;
        let job = Job::new(&JobLimits {
            process_memory: 32 * 1024 * 1024 * 1024,
            process_cpu: Duration::from_secs(10 * 365 * 24 * 60 * 60),
            processes: 1,
        })?;
        let process = spawn(&Launch {
            application: &executable,
            command_line: OsStr::new("misty-agents.exe worker"),
            environment: &environment_block(system_variables()),
            directory: folder.path(),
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
            Process {
                _process: process,
                job,
                _folder: folder,
            },
            input,
            output,
        ))
    }
}

/// The worker gives up files, the network and starting programs itself as it starts, and quits if it can't.
#[cfg(target_os = "linux")]
mod platform {
    use std::path::Path;
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

    pub(super) struct Process(Child);

    impl Process {
        pub(super) fn end(mut self) {
            // SAFETY: the worker leads its own process group; this only signals that group.
            unsafe {
                libc::kill(-(self.0.id() as i32), libc::SIGKILL);
            }
            let _ = self.0.wait();
        }
    }

    pub(super) fn start(program: &Path) -> Result<(Process, ChildStdin, ChildStdout), String> {
        use std::os::unix::process::CommandExt;
        let mut command = Command::new(program);
        command
            .arg("worker")
            .env_clear()
            .env("LANG", "C")
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .process_group(0);
        // SAFETY: only setrlimit runs between fork and exec.
        unsafe {
            command.pre_exec(|| {
                for (limit, most) in [
                    (libc::RLIMIT_FSIZE, 0),
                    (libc::RLIMIT_NOFILE, 256),
                    (libc::RLIMIT_CORE, 0),
                ] {
                    let most = libc::rlimit {
                        rlim_cur: most,
                        rlim_max: most,
                    };
                    if libc::setrlimit(limit, &most) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        let mut child = command
            .spawn()
            .map_err(|_| "Misty's worker didn't start.".to_owned())?;
        match (child.stdin.take(), child.stdout.take()) {
            (Some(input), Some(output)) => Ok((Process(child), input, output)),
            _ => {
                Process(child).end();
                Err("Misty's worker didn't start.".to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worker_is_found_beside_the_build() {
        let found = program().unwrap();
        assert!(found.is_absolute(), "{}", found.display());
        assert!(found
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(PROGRAM)));
    }

    #[test]
    fn the_development_bundle_finds_its_worker_in_the_build_folder() {
        assert_eq!(
            development_build(Path::new(
                "/work/target/debug/misty-dev-apps/Misty.app/Contents/MacOS"
            )),
            Some(PathBuf::from("/work/target/debug"))
        );
        assert_eq!(
            development_build(Path::new("/Applications/Misty.app/Contents/MacOS")),
            None
        );
    }
}

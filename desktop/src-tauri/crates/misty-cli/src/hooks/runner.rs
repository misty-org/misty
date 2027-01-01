use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};

use crate::process::CommandSpec;

#[derive(Debug)]
pub struct Failed(pub i32);

impl std::fmt::Display for Failed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "a check failed (exit code {})", self.0)
    }
}

impl std::error::Error for Failed {}

pub struct Step {
    pub name: &'static str,
    pub commands: Vec<CommandSpec>,
}

impl Step {
    pub fn new(name: &'static str, commands: impl IntoIterator<Item = CommandSpec>) -> Self {
        Self {
            name,
            commands: commands.into_iter().collect(),
        }
    }
}

static PASSES: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

pub fn remember_passes(folder: PathBuf, tree: String) {
    if let Ok(mut passes) = PASSES.lock() {
        *passes = Some((folder, tree));
    }
}

fn pass_record(name: &str) -> Option<(PathBuf, String)> {
    let passes = PASSES.lock().ok()?;
    let (folder, tree) = passes.as_ref()?;
    Some((folder.join(name), tree.clone()))
}

pub fn run(name: &str, suite: impl FnOnce() -> Result<()>) -> Result<()> {
    let record = pass_record(name);
    if let Some((file, tree)) = &record {
        if std::fs::read_to_string(file).is_ok_and(|passed| passed.trim() == tree) {
            println!("✓ {name} (passed on this code)");
            return Ok(());
        }
    }
    println!("── {name}");
    let started = Instant::now();
    suite()?;
    if let Some((file, tree)) = &record {
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(file, tree);
    }
    println!("✓ {name} ({}s)", started.elapsed().as_secs());
    Ok(())
}

pub fn every(names: &[&str], suite: impl Fn(&str) -> Result<()>) -> Result<()> {
    let mut failed = Vec::new();
    for &name in names {
        if let Err(error) = run(name, || suite(name)) {
            println!("✗ {name}: {error:#}");
            failed.push(name);
        }
    }
    if failed.is_empty() {
        return Ok(());
    }
    let summary = format!(
        "{} of {} checks failed: {}",
        failed.len(),
        names.len(),
        failed.join(", ")
    );
    println!("✗ {summary}");
    Err(anyhow::anyhow!(summary))
}

pub fn commands(directory: &Path, commands: impl IntoIterator<Item = CommandSpec>) -> Result<()> {
    for command in commands {
        let code = command.exit_code(directory)?;
        if code != 0 {
            return Err(Failed(code).into());
        }
    }
    Ok(())
}

pub fn jobs() -> String {
    std::env::var("MISTY_HOOK_JOBS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|jobs| *jobs > 0)
        .unwrap_or(4)
        .to_string()
}

pub fn light(command: CommandSpec) -> CommandSpec {
    let jobs = jobs();
    command
        .env("CARGO_BUILD_JOBS", &jobs)
        .env("RUST_TEST_THREADS", &jobs)
        .env("GOMAXPROCS", &jobs)
}

pub fn in_turn(directory: &Path, steps: Vec<Step>) -> Result<()> {
    let output = Arc::new(Mutex::new(()));
    for step in steps {
        println!("▶ {}", step.name);
        let started = Instant::now();
        for command in step.commands {
            let code = stream(directory, &light(command), step.name, &output);
            if code != 0 {
                println!("✗ {}", step.name);
                return Err(Failed(code).into());
            }
        }
        println!("✓ {} ({}s)", step.name, started.elapsed().as_secs());
    }
    Ok(())
}

fn stream(directory: &Path, command: &CommandSpec, name: &str, output: &Arc<Mutex<()>>) -> i32 {
    let child = command
        .command(directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            let _guard = output.lock();
            println!("[{name}] could not start {}: {error}", command.display());
            return 127;
        }
    };
    let readers: Vec<_> = [
        child
            .stdout
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|pipe| {
        let output = output.clone();
        let name = name.to_string();
        thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _guard = output.lock();
                println!("[{name}] {line}");
            }
        })
    })
    .collect();
    for reader in readers {
        let _ = reader.join();
    }
    child
        .wait()
        .map(|status| status.code().unwrap_or(1))
        .unwrap_or(1)
}

pub fn sequence(root: &Path, limit: u64, suites: &[&str]) -> Result<()> {
    let started = Instant::now();
    let over = || limit > 0 && started.elapsed().as_secs() >= limit;
    let (program, before) = crate::myself::program()?;
    let mut unfinished = Vec::new();
    for &name in suites {
        if over() {
            unfinished.push(name);
            continue;
        }
        let mut child = spawn_suite(&program, before, root, name)?;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break Some(status);
            }
            if over() {
                stop_group(&mut child);
                unfinished.push(name);
                break None;
            }
            thread::sleep(Duration::from_millis(200));
        };
        if let Some(status) = status {
            if !status.success() {
                return Err(Failed(status.code().unwrap_or(1)).into());
            }
        }
    }
    if !unfinished.is_empty() {
        println!(
            "⚠ Stopped at the {limit}s limit, so these weren't fully checked: {}.",
            unfinished.join(" ")
        );
    }
    Ok(())
}

fn spawn_suite(program: &Path, before: &[&str], root: &Path, name: &str) -> Result<Child> {
    let mut command = std::process::Command::new(program);
    command
        .args(before)
        .args(["hook", "run", name])
        .current_dir(root);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
        .spawn()
        .with_context(|| format!("could not start the {name} suite"))
}

#[cfg(unix)]
fn stop_group(child: &mut Child) {
    let group = -(child.id() as i32);
    // SAFETY: kill only sends a signal; a group that has already gone just fails.
    unsafe { libc::kill(group, libc::SIGTERM) };
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && unsafe { libc::kill(group, 0) } == 0 {
        let _ = child.try_wait();
        thread::sleep(Duration::from_millis(500));
    }
    unsafe { libc::kill(group, libc::SIGKILL) };
    let _ = child.wait();
}

#[cfg(not(unix))]
fn stop_group(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

//! Asks nah (<https://github.com/manuelschipper/nah>, MIT) about a command. `misty-agents` carries the program and puts
//! it in Misty's own folder the first time it is needed.
//!
//! nah says everything it finds, and the person's switches in `rules.rs` say what counts. So where nobody used nah
//! before, all its rules are switched on in `~/.nah`. A nah the person set up themself stays as it is.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "keeps the guard's own program in Misty's folder"
)]

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::{Mutex, OnceCell};

use super::rules::Rules;

/// nah gives up by itself long before this.
const LONGEST: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
struct Decision {
    verdict: String,
    reason: String,
    #[serde(default)]
    rules: Vec<Rule>,
}

#[derive(Deserialize)]
struct Rule {
    id: String,
    /// Only in the list of all rules.
    #[serde(default)]
    switch: Option<String>,
}

#[derive(Deserialize)]
struct Catalog {
    rules: Vec<Rule>,
}

#[cfg(nah)]
mod packed {
    pub const PROGRAM: &[u8] = include_bytes!(env!("NAH_PACKED"));
    pub const SHA256: &str = env!("NAH_SHA256");
}

#[cfg(nah)]
fn is_whole(path: &Path) -> bool {
    use sha2::{Digest, Sha256};
    std::fs::read(path).is_ok_and(|bytes| {
        let sum = Sha256::digest(bytes);
        sum.iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
            == packed::SHA256
    })
}

/// Puts the program in its place, unless the right one is there.
#[cfg(nah)]
fn unpack() -> io::Result<PathBuf> {
    use std::io::Write;
    let folder = crate::engine::private_files::home();
    let path = folder.join(format!(
        "nah-{}{}",
        &packed::SHA256[..12],
        std::env::consts::EXE_SUFFIX
    ));
    if is_whole(&path) {
        return Ok(path);
    }
    std::fs::create_dir_all(&folder)?;
    let mut file = tempfile::Builder::new();
    file.prefix("nah-new-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let mut file = file.tempfile_in(&folder)?;
    io::copy(
        &mut flate2::read::GzDecoder::new(packed::PROGRAM),
        &mut file,
    )?;
    file.flush()?;
    // Closed first: a program that is still open for writing can't start.
    match file.into_temp_path().persist(&path) {
        Ok(()) => {}
        // Another Misty was first, and Windows doesn't replace a program that runs.
        Err(_) if is_whole(&path) => return Ok(path),
        Err(failed) => return Err(failed.error),
    }
    for old in std::fs::read_dir(&folder)?.flatten() {
        if old.path() != path && old.file_name().to_string_lossy().starts_with("nah-") {
            let _ = std::fs::remove_file(old.path());
        }
    }
    Ok(path)
}

#[cfg(not(nah))]
fn unpack() -> io::Result<PathBuf> {
    Err(io::ErrorKind::NotFound.into())
}

/// The program, checked once for as long as Misty runs.
pub async fn program() -> io::Result<&'static Path> {
    static PROGRAM: OnceCell<PathBuf> = OnceCell::const_new();
    PROGRAM
        .get_or_try_init(|| async { tokio::task::spawn_blocking(unpack).await? })
        .await
        .map(PathBuf::as_path)
}

fn nah(program: &Path, env: &[(OsString, OsString)]) -> Command {
    let mut command = Command::new(program);
    // A test never touches the person's own nah.
    #[cfg(test)]
    command.env("HOME", crate::engine::private_files::home());
    command
        .envs(env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    command
}

/// Where nah keeps its switches, for a program with this environment.
fn settings(env: &[(OsString, OsString)]) -> Option<PathBuf> {
    env.iter()
        .find(|(name, _)| name == "HOME")
        .map(|(_, home)| PathBuf::from(home))
        .or_else(|| {
            if cfg!(test) {
                return Some(crate::engine::private_files::home());
            }
            dirs::home_dir()
        })
        .map(|home| home.join(".nah"))
}

/// Every rule that nah can switch, and whether it is on there.
pub(super) async fn catalog(
    program: &Path,
    env: &[(OsString, OsString)],
) -> io::Result<Vec<(String, bool)>> {
    let listed = nah(program, env)
        .args(["guards", "--json"])
        .output()
        .await?;
    let catalog: Catalog = serde_json::from_slice(&listed.stdout)?;
    let rules = catalog.rules.into_iter();
    Ok(rules
        .filter_map(|rule| Some((rule.id, rule.switch? == "on")))
        .collect())
}

/// Switches everything on where nobody used nah before. Elsewhere it only learns what the person left off.
async fn settle(program: &Path, env: &[(OsString, OsString)], rules: &Rules) -> io::Result<()> {
    if settings(env).is_some_and(|folder| !folder.exists()) {
        let done = nah(program, env)
            .args(["guards", "strict"])
            .status()
            .await?;
        if !done.success() {
            return Err(io::Error::other("nah's rules couldn't be switched on"));
        }
    }
    let all = catalog(program, env).await?;
    let off: Vec<String> = all
        .into_iter()
        .filter_map(|(id, on)| (!on).then_some(id))
        .collect();
    rules.off_in_nah(&off)
}

/// Why a person has to say yes to this command, or nothing when it may go on.
pub async fn holds(
    text: &str,
    cwd: &Path,
    env: &[(OsString, OsString)],
    rules: &Rules,
) -> io::Result<Option<String>> {
    static SETTLED: Mutex<BTreeSet<Option<PathBuf>>> = Mutex::const_new(BTreeSet::new());
    let program = program().await?;
    let mut settled = SETTLED.lock().await;
    if !settled.contains(&settings(env)) {
        settle(program, env, rules).await?;
        settled.insert(settings(env));
    }
    drop(settled);
    let call = json!({ "v": 1, "tool": "Bash", "input": { "command": text }, "cwd": cwd });
    let mut child = nah(program, env)
        .arg("decide")
        .stdin(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let asked = async {
        stdin.write_all(call.to_string().as_bytes()).await?;
        drop(stdin);
        child.wait_with_output().await
    };
    let done = tokio::time::timeout(LONGEST, asked).await??;
    let decision: Decision = serde_json::from_slice(&done.stdout)?;
    match decision.verdict.as_str() {
        "delegate" => Ok(None),
        // It couldn't finish, and names nothing that it fears.
        "block" if decision.rules.is_empty() => Ok(Some(sentence(&decision.reason))),
        "block" => Ok(why(&decision, rules)),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// Why this waits, by the first rule that counts.
fn why(decision: &Decision, rules: &Rules) -> Option<String> {
    let named = decision.rules.iter().map(|rule| rule.id.as_str());
    let label = rules.first_on(named)?;
    // nah gives the reason of the first rule it names. When that one is off, the other's label says it.
    let leading = decision.rules.first().map(|rule| rule.id.as_str());
    if let (Some(label), None) = (label, rules.first_on(leading.into_iter())) {
        let (first, rest) = label.split_at(1);
        return Some(format!("This would {}{rest}.", first.to_lowercase()));
    }
    let reason = leading
        .and_then(|id| decision.reason.strip_prefix(id)?.strip_prefix(": "))
        .unwrap_or(&decision.reason);
    Some(sentence(reason))
}

fn sentence(text: &str) -> String {
    let mut letters = text.trim_end_matches('.').chars();
    match letters.next() {
        Some(first) => first
            .to_uppercase()
            .chain(letters)
            .chain(std::iter::once('.'))
            .collect(),
        None => "This may lose something for good.".into(),
    }
}

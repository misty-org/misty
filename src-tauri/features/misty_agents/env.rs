use std::ffi::OsString;
#[cfg(windows)]
use std::path::{Path, PathBuf};
use std::process::Command;

const FAILED: i32 = 1;

pub fn run(args: &[OsString]) -> i32 {
    let (Some(file), Some(program)) = (args.first(), args.get(1)) else {
        eprintln!("misty-agents env: needs a keys file and a command");
        return FAILED;
    };
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("misty-agents env: can't read the keys: {error}");
            return FAILED;
        }
    };
    let mut command = command_for(program);
    command.args(&args[2..]);
    for (name, value) in text.lines().filter_map(pair) {
        command.env(name, value);
    }
    start(command)
}

fn pair(line: &str) -> Option<(String, String)> {
    let (name, raw) = line.trim().split_once('=')?;
    let name = name.trim();
    if name.is_empty() || name.starts_with('#') {
        return None;
    }
    Some((name.to_owned(), unquote(raw.trim())))
}

fn unquote(raw: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => quoted = !quoted,
            '\\' if !quoted => {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(unix)]
fn command_for(program: &OsString) -> Command {
    Command::new(program)
}

#[cfg(windows)]
fn command_for(program: &OsString) -> Command {
    let found = find_on_path(Path::new(program)).unwrap_or_else(|| PathBuf::from(program));
    let wrapper = found
        .extension()
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| {
            ending.eq_ignore_ascii_case("cmd") || ending.eq_ignore_ascii_case("bat")
        });
    if wrapper {
        let mut command = Command::new("cmd");
        command.arg("/c").arg(found);
        command
    } else {
        Command::new(found)
    }
}

#[cfg(windows)]
fn find_on_path(program: &Path) -> Option<PathBuf> {
    if program.extension().is_some() || program.components().count() > 1 {
        return Some(program.to_path_buf());
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for ending in ["exe", "cmd", "bat"] {
            let candidate = dir.join(program).with_extension(ending);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(unix)]
fn start(mut command: Command) -> i32 {
    use std::os::unix::process::CommandExt;
    let error = command.exec();
    eprintln!("misty-agents env: can't start the server: {error}");
    FAILED
}

#[cfg(windows)]
fn start(mut command: Command) -> i32 {
    match command.status() {
        Ok(status) => status.code().unwrap_or(FAILED),
        Err(error) => {
            eprintln!("misty-agents env: can't start the server: {error}");
            FAILED
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_quoted_keys_misty_writes() {
        assert_eq!(
            pair("BRAVE_API_KEY='a'\\''b c'"),
            Some(("BRAVE_API_KEY".into(), "a'b c".into()))
        );
        assert_eq!(pair("# note"), None);
        assert_eq!(pair(""), None);
    }
}

//! Finds language servers and formatters: first in the project, then where a login shell would find
//! them, the same way Misty finds agent CLIs. An app opened from the Dock has almost no `PATH`.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::lsp::LspLanguage;

const FORMAT_TIME: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
pub(crate) struct Program {
    pub program: PathBuf,
    pub args: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct InstallPlan {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub display: String,
}

/// Every folder programs are looked for in, as a `PATH`.
pub(crate) fn search_path() -> OsString {
    let usual = engine::run_env::usual_path();
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    // Where `go install` and `pip install --user` put programs.
    let more = std::env::var_os("GOBIN")
        .map(PathBuf::from)
        .into_iter()
        .chain(
            home.map(PathBuf::from)
                .into_iter()
                .flat_map(|home| [home.join("go/bin"), home.join(".local/bin")]),
        );
    let folders: Vec<PathBuf> = std::env::split_paths(&usual).chain(more).collect();
    std::env::join_paths(folders).unwrap_or(usual)
}

fn find(name: &str) -> Vec<PathBuf> {
    which::which_in_all(name, Some(search_path()), ".")
        .map(Iterator::collect)
        .unwrap_or_default()
}

/// A program kept in the project itself.
fn in_folder(folder: &Path, name: &str, windows: bool) -> Option<PathBuf> {
    // On Windows the file without an ending is a shell script, which can't be started.
    let endings: &[&str] = if windows {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    endings
        .iter()
        .map(|ending| folder.join(format!("{name}{ending}")))
        .find(|path| path.is_file())
}

fn in_project(root: &Path, name: &str, windows: bool) -> Option<PathBuf> {
    let inside = if windows { "Scripts" } else { "bin" };
    [
        root.join("node_modules/.bin"),
        root.join(".venv").join(inside),
        root.join("venv").join(inside),
    ]
    .iter()
    .find_map(|folder| in_folder(folder, name, windows))
}

/// rustup puts a stand-in for every tool next to itself, whether or not the tool is installed. Asks
/// rustup for the real one.
fn behind_rustup(root: &Path, found: &Path) -> Option<PathBuf> {
    let rustup = in_folder(found.parent()?, "rustup", cfg!(windows));
    let is_stand_in = rustup.as_deref().is_some_and(|rustup| {
        let same_file = std::fs::canonicalize(found).ok() == std::fs::canonicalize(rustup).ok();
        let size = |path: &Path| std::fs::metadata(path).map(|it| it.len()).ok();
        same_file || size(found) == size(rustup)
    });
    if !is_stand_in {
        return Some(found.to_path_buf());
    }
    let output = quiet(&rustup?)
        .args(["which", "rust-analyzer"])
        .env("RUSTUP_AUTO_INSTALL", "0")
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let real = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    (output.status.success() && real.is_file()).then_some(real)
}

pub(crate) fn find_server(root: &Path, language: LspLanguage) -> Option<Program> {
    let choices: &[(&str, &[&str])] = match language {
        LspLanguage::Typescript => &[
            ("typescript-language-server", &["--stdio"]),
            ("vtsls", &["--stdio"]),
        ],
        LspLanguage::Python => &[
            ("pyright-langserver", &["--stdio"]),
            ("basedpyright-langserver", &["--stdio"]),
            ("pylsp", &[]),
        ],
        LspLanguage::Rust => &[("rust-analyzer", &[])],
        LspLanguage::Go => &[("gopls", &[])],
    };
    choices.iter().find_map(|(name, args)| {
        let program = match language {
            LspLanguage::Rust => find(name)
                .iter()
                .find_map(|found| behind_rustup(root, found)),
            _ => in_project(root, name, cfg!(windows)).or_else(|| find(name).into_iter().next()),
        }?;
        Some(Program {
            program,
            args: args.iter().map(ToString::to_string).collect(),
        })
    })
}

/// A program that lays out Python files. Python's servers can't.
pub(crate) fn find_formatter(root: &Path, language: LspLanguage) -> Option<Program> {
    if language != LspLanguage::Python {
        return None;
    }
    let ruff = ("ruff", vec!["format", "--stdin-filename"]);
    let black = ("black", vec!["-q", "--stdin-filename"]);
    let uses_black = std::fs::read_to_string(root.join("pyproject.toml"))
        .is_ok_and(|text| text.contains("[tool.black]") && !text.contains("[tool.ruff.format]"));
    let choices = if uses_black {
        [black, ruff]
    } else {
        [ruff, black]
    };
    choices.into_iter().find_map(|(name, args)| {
        let program =
            in_project(root, name, cfg!(windows)).or_else(|| find(name).into_iter().next())?;
        Some(Program {
            program,
            args: args.into_iter().map(String::from).collect(),
        })
    })
}

/// Lays out `text` as the file at `relative`, without touching the file.
pub(crate) fn format_text(
    formatter: &Program,
    root: &Path,
    relative: &str,
    text: &str,
) -> Result<String, String> {
    const FAILED: &str = "Couldn't format this file.";
    let mut child = quiet(&formatter.program)
        .args(&formatter.args)
        .args([relative, "-"])
        .current_dir(root)
        .env("PATH", search_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| FAILED)?;
    let mut stdin = child.stdin.take().ok_or(FAILED)?;
    let mut stdout = child.stdout.take().ok_or(FAILED)?;
    let mut stderr = child.stderr.take().ok_or(FAILED)?;
    let input = text.to_owned();
    std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let read = std::thread::spawn(move || std::io::read_to_string(&mut stdout));
    let complaint = std::thread::spawn(move || std::io::read_to_string(&mut stderr));
    let started = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|_| FAILED)? {
            Some(status) => break status,
            None if started.elapsed() > FORMAT_TIME => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Formatting took too long.".into());
            }
            None => std::thread::sleep(Duration::from_millis(15)),
        }
    };
    let output = read.join().ok().and_then(Result::ok).ok_or(FAILED)?;
    if status.success() {
        return Ok(output);
    }
    let complaint = complaint
        .join()
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    Err(match complaint.trim().lines().next() {
        Some(line) => format!("{FAILED} {line}"),
        None => FAILED.into(),
    })
}

/// A command that opens no console window on Windows.
pub(crate) fn quiet(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

pub(crate) fn install_plan_for(language: LspLanguage) -> (Option<InstallPlan>, String) {
    let plan = |program: &str, args: &[&str]| {
        let display = format!("{program} {}", args.join(" "));
        let plan = find(program).into_iter().next().map(|found| InstallPlan {
            program: found,
            args: args.iter().map(ToString::to_string).collect(),
            display: display.clone(),
        });
        (plan, display)
    };
    match language {
        LspLanguage::Typescript => plan(
            "npm",
            &["install", "-g", "typescript-language-server", "typescript"],
        ),
        LspLanguage::Python => {
            let npm = plan("npm", &["install", "-g", "pyright"]);
            if npm.0.is_some() {
                return npm;
            }
            let pip = plan("pip3", &["install", "pyright"]);
            if pip.0.is_some() {
                return pip;
            }
            plan("pip", &["install", "pyright"])
        }
        LspLanguage::Rust => plan("rustup", &["component", "add", "rust-analyzer"]),
        LspLanguage::Go => plan("go", &["install", "golang.org/x/tools/gopls@latest"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: PathBuf, text: &str) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }

    #[test]
    fn install_hints_cover_all_four_languages() {
        for language in [
            LspLanguage::Typescript,
            LspLanguage::Python,
            LspLanguage::Rust,
            LspLanguage::Go,
        ] {
            assert!(!install_plan_for(language).1.trim().is_empty());
        }
    }

    #[test]
    fn a_server_in_the_project_comes_first() {
        let temp = tempfile::tempdir().unwrap();
        let name = "typescript-language-server";
        let ending = if cfg!(windows) { ".cmd" } else { "" };
        let own = put(
            temp.path()
                .join(format!("node_modules/.bin/{name}{ending}")),
            "",
        );
        let found = find_server(temp.path(), LspLanguage::Typescript).unwrap();
        assert_eq!(found.program, own);
        assert_eq!(found.args, ["--stdio"]);
    }

    #[test]
    fn windows_programs_are_found_by_their_endings() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        put(root.join("node_modules/.bin/vtsls"), "a shell script");
        assert_eq!(in_project(root, "vtsls", true), None);
        let command = put(root.join("node_modules/.bin/vtsls.cmd"), "");
        assert_eq!(in_project(root, "vtsls", true), Some(command));
        let python = put(root.join(".venv/Scripts/ruff.exe"), "");
        assert_eq!(in_project(root, "ruff", true), Some(python));
        assert_eq!(in_project(root, "ruff", false), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_rustup_stand_in_is_not_an_installed_server() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let real = put(root.join("toolchain/rust-analyzer"), "");
        let rustup = put(root.join("bin/rustup"), "#!/bin/sh\nexit 1\n");
        let stand_in = root.join("bin/rust-analyzer");
        std::os::unix::fs::symlink(&rustup, &stand_in).unwrap();
        assert_eq!(behind_rustup(root, &stand_in), None);
        put(rustup, &format!("#!/bin/sh\necho '{}'\n", real.display()));
        assert_eq!(behind_rustup(root, &stand_in), Some(real));
        let own = put(root.join("other/rust-analyzer"), "a real one");
        assert_eq!(behind_rustup(root, &own), Some(own.clone()));
    }

    #[cfg(unix)]
    #[test]
    fn python_is_laid_out_by_the_projects_own_formatter() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        put(
            root.join(".venv/bin/ruff"),
            "#!/bin/sh\n[ \"$3\" = src/a.py ] && sed 's/=/ = /'\n",
        );
        let formatter = find_formatter(root, LspLanguage::Python).unwrap();
        assert_eq!(
            format_text(&formatter, root, "src/a.py", "x=1\n").unwrap(),
            "x = 1\n"
        );
        put(
            root.join(".venv/bin/ruff"),
            "#!/bin/sh\ncat >/dev/null\necho 'error: bad syntax' >&2\nexit 2\n",
        );
        assert!(format_text(&formatter, root, "src/a.py", "x=")
            .unwrap_err()
            .contains("bad syntax"));
        assert!(find_formatter(root, LspLanguage::Go).is_none());
    }
}

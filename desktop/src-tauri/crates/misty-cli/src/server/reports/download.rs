use std::{
    path::{Path, PathBuf},
    process::Stdio,
};

use anyhow::{bail, Context, Result};

use super::{
    api::{curl, Server},
    id, show,
};
use crate::sign_in::http;

/// Saves a reported file where only this user can read it, never over another file. The signed
/// address it comes from works for anyone, so it goes to curl on standard input, not on the
/// command line, and the operator token isn't sent with it.
pub(super) fn save(
    server: &Server,
    report: &str,
    file: &str,
    output: Option<&Path>,
) -> Result<(PathBuf, u64)> {
    let descriptor = server.call(
        "GET",
        &format!("/reports/{}/files/{}", id(report)?, id(file)?),
        None,
    )?;
    let address = descriptor["url"]
        .as_str()
        .context("the server's answer had no download address")?;
    let protocol = protocol(address, server.host().is_none())?;
    let name = file_name(descriptor["filename"].as_str().unwrap_or_default());
    let path = match output {
        Some(folder) if folder.is_dir() => folder.join(name),
        Some(path) => path.to_owned(),
        None => PathBuf::from(name),
    };
    let taken = || {
        format!(
            "{} already exists; choose another place with --output",
            path.display()
        )
    };
    if path.symlink_metadata().is_ok() {
        bail!(taken());
    }
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let partial = tempfile::NamedTempFile::new_in(folder)
        .with_context(|| format!("could not write in {}", folder.display()))?;
    let output = curl(&[
        "--fail",
        "--proto",
        protocol,
        "--connect-timeout",
        "30",
        "--speed-limit",
        "1",
        "--speed-time",
        "60",
    ])
    .send(
        server.directory(),
        http::config(address, &[])?.as_bytes(),
        Stdio::from(partial.reopen()?),
    )?;
    if !output.status.success() {
        bail!(
            "could not download the file: {}",
            http::failure(&output.stderr)
        );
    }
    let size = partial.as_file().metadata()?.len();
    partial
        .persist_noclobber(&path)
        .map_err(|error| match error.error.kind() {
            std::io::ErrorKind::AlreadyExists => anyhow::anyhow!(taken()),
            _ => anyhow::Error::new(error.error)
                .context(format!("could not write {}", path.display())),
        })?;
    Ok((path, size))
}

/// Files come over HTTPS. Only the development server may name one on this computer.
fn protocol(address: &str, development: bool) -> Result<&'static str> {
    let url = url::Url::parse(address).context("the server's download address isn't one")?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    match url.scheme() {
        "https" => Ok("=https"),
        "http" if development && local => Ok("=http"),
        _ => bail!("the server's download address isn't https"),
    }
}

/// The reported file's own name, made safe to save under: one plain name that no shell or folder
/// listing treats specially.
fn file_name(name: &str) -> String {
    let name: String = show::line(name)
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            character => character,
        })
        .collect();
    let mut name = name
        .trim_matches([' ', '.'])
        .trim_start_matches('-')
        .to_owned();
    while name.len() > 200 {
        name.pop();
    }
    if name.is_empty() {
        "reported-file".to_owned()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reported_name_cannot_choose_where_it_is_saved() {
        for (given, kept) in [
            ("holiday photo.png", "holiday photo.png"),
            ("../../.ssh/authorized_keys", "_.._.ssh_authorized_keys"),
            (".zshrc", "zshrc"),
            ("-rf", "rf"),
            ("C:\\run.exe", "C__run.exe"),
            ("a\u{1b}[31m\u{202e}gnp.exe\n", "a[31mgnp.exe"),
            ("..", "reported-file"),
            ("", "reported-file"),
        ] {
            assert_eq!(file_name(given), kept, "{given:?}");
        }
        assert_eq!(file_name(&"é".repeat(300)).len(), 200);
    }

    #[test]
    fn files_come_over_https_except_from_this_computers_own_server() {
        assert_eq!(protocol("https://r2.example/x", false).unwrap(), "=https");
        assert_eq!(protocol("http://127.0.0.1:9/x", true).unwrap(), "=http");
        for (address, development) in [
            ("http://127.0.0.1:9/x", false),
            ("http://r2.example/x", true),
            ("file:///etc/passwd", true),
            ("nonsense", true),
        ] {
            assert!(protocol(address, development).is_err(), "{address}");
        }
    }
}

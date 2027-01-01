use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestKind {
    Command,
    FileRead,
    FileChange,
    McpElicitation,
    Permission,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Touches {
    Paths(Vec<String>),
    Unknown,
}

#[allow(
    clippy::disallowed_methods,
    reason = "decides where a path really lands before anything is read or written there; nothing is opened"
)]
pub fn real_path(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let parts: Vec<Component<'_>> = path.components().collect();
    let mut cut = parts.len();
    while cut > 0 {
        let prefix: PathBuf = parts[..cut].iter().collect();
        match std::fs::canonicalize(&prefix) {
            Ok(real) => {
                let mut real = crate::starts::files::plain_path(&real);
                for part in &parts[cut..] {
                    match part {
                        Component::Normal(name) => real.push(name),
                        _ => return None,
                    }
                }
                return Some(real);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        if std::fs::symlink_metadata(&prefix).is_ok() {
            return None;
        }
        cut -= 1;
    }
    None
}

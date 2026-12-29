//! The programs a person installed in their own home folder, such as Node from a version manager or Rust from rustup.
//! A locked command can't read the home folder, so without these most projects couldn't run their own tests.
//! They are opened for reading only, and only the programs: never where such a tool keeps a sign-in.

use std::path::{Path, PathBuf};

/// Folders in the home folder where a tool keeps nothing but programs it installed.
const PROGRAM_FOLDERS: &[&str] = &[
    ".rustup/toolchains",
    ".cargo/bin",
    ".nvm/versions",
    ".volta/bin",
    ".volta/tools",
    ".fnm/node-versions",
    ".local/share/fnm/node-versions",
    "Library/Application Support/fnm/node-versions",
    ".local/share/mise/installs",
    ".local/share/pnpm",
    "Library/pnpm",
    ".asdf/installs",
    ".asdf/shims",
    ".pyenv/versions",
    ".pyenv/shims",
    ".pyenv/libexec",
    ".rbenv/versions",
    ".rbenv/shims",
    ".rbenv/libexec",
    ".local/share/uv/python",
    ".local/bin",
    ".bun/bin",
    ".deno/bin",
    ".sdkman/candidates",
    "go/bin",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Toolchains {
    pub folders: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
}

/// What is there for the person who runs Misty.
pub fn mine() -> Toolchains {
    dirs::home_dir()
        .map(|home| installed(&home))
        .unwrap_or_default()
}

/// What is there for the person whose home folder this is.
pub fn installed(home: &Path) -> Toolchains {
    let mut found = Toolchains {
        folders: PROGRAM_FOLDERS
            .iter()
            .map(|folder| home.join(folder))
            .filter(|folder| folder.is_dir())
            .collect(),
        env: Vec::new(),
    };
    // The programs in `.cargo/bin` look here for the Rust they stand for.
    let rustup = home.join(".rustup");
    let settings = rustup.join("settings.toml");
    if let (true, Some(folder)) = (settings.is_file(), rustup.to_str()) {
        found
            .env
            .push(("RUSTUP_HOME".to_owned(), folder.to_owned()));
        found.folders.push(settings);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folders_with_programs_are_opened() {
        let home = tempfile::tempdir().unwrap();
        for folder in [
            ".cargo/bin",
            ".cargo/registry",
            ".rustup/toolchains",
            ".nvm/versions",
        ] {
            std::fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        std::fs::write(home.path().join(".cargo/credentials.toml"), "token").unwrap();
        std::fs::write(home.path().join(".rustup/settings.toml"), "").unwrap();
        let found = installed(home.path());
        assert_eq!(
            found.folders,
            [
                ".rustup/toolchains",
                ".cargo/bin",
                ".nvm/versions",
                ".rustup/settings.toml"
            ]
            .map(|folder| home.path().join(folder))
        );
        assert_eq!(found.env[0].0, "RUSTUP_HOME");
        assert_eq!(
            installed(&home.path().join("nobody")),
            Toolchains::default()
        );
    }
}

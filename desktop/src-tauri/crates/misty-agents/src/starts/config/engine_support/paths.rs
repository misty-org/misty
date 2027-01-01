use std::path::PathBuf;
use std::sync::OnceLock;

pub static ENGINES_HOME: OnceLock<PathBuf> = OnceLock::new();

pub fn init(misty_root: &std::path::Path) {
    let _ = ENGINES_HOME.set(engines_in(misty_root));
}

pub fn engines_in(misty_root: &std::path::Path) -> PathBuf {
    misty_root
        .join(misty_core::files::paths::SHARED_FOLDER)
        .join("engines")
}

pub fn home_dir() -> PathBuf {
    #[cfg(any(test, feature = "test-fixtures"))]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home);
        }
        #[cfg(windows)]
        if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return PathBuf::from(profile);
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn app_home() -> PathBuf {
    #[cfg(any(test, feature = "test-fixtures"))]
    {
        // Tests write only under the folder they were given, never in the real one.
        let root = misty_core::files::paths::misty_root_dir();
        return engines_in(&root.unwrap_or_else(|| home_dir().join(".misty")));
    }
    #[allow(unreachable_code)]
    ENGINES_HOME
        .get()
        .cloned()
        .unwrap_or_else(|| engines_in(&home_dir().join(".misty")))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallRoot {
    pub engines: PathBuf,
}

impl InstallRoot {
    pub fn here() -> Self {
        Self::at(app_home())
    }

    pub fn at(engines: PathBuf) -> Self {
        Self { engines }
    }

    pub fn engine_dir(&self, engine: &str) -> PathBuf {
        self.engines.join(engine)
    }

    pub fn program_dirs(&self, engine: &str) -> Vec<PathBuf> {
        let dir = self.engine_dir(engine);
        vec![dir.join("bin"), dir.join("node_modules").join(".bin")]
    }

    pub fn node_dir(&self) -> PathBuf {
        self.engines
            .parent()
            .map(|misty| misty.join("runtime"))
            .unwrap_or_else(|| self.engines.join("runtime"))
            .join("node")
    }

    pub fn node_bin_dir(&self) -> PathBuf {
        if cfg!(windows) {
            self.node_dir()
        } else {
            self.node_dir().join("bin")
        }
    }

    pub fn all_program_dirs(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = super::config::ENGINES
            .iter()
            .flat_map(|engine| self.program_dirs(engine))
            .collect();
        dirs.push(self.node_bin_dir());
        dirs
    }
}

pub fn own_copy_env(bin: &str) -> Vec<(&'static str, &'static str)> {
    own_copy_env_in(&InstallRoot::here(), bin)
}

pub fn own_copy_env_in(root: &InstallRoot, bin: &str) -> Vec<(&'static str, &'static str)> {
    let path = std::path::Path::new(bin);
    let folder = root.engine_dir("claude");
    let inside = path.is_absolute()
        && (path.starts_with(&folder)
            || misty_core::files::fs::canonicalize(&folder).is_ok_and(|folder| {
                program_real_path(path).is_some_and(|bin| bin.starts_with(folder))
            }));
    if inside {
        vec![("DISABLE_AUTOUPDATER", "1")]
    } else {
        Vec::new()
    }
}

#[allow(clippy::disallowed_methods)]
pub fn program_real_path(path: &std::path::Path) -> Option<std::path::PathBuf> {
    std::fs::canonicalize(path).ok()
}

pub fn own_copy_command(bin: &str) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(bin);
    command.envs(own_copy_env(bin));
    command
}

pub fn installed_program_dirs() -> Vec<PathBuf> {
    InstallRoot::here().all_program_dirs()
}

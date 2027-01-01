use std::{
    env,
    path::{Path, PathBuf},
};

use anyhow::Result;

use crate::workspace::Workspace;

#[derive(Debug, Clone)]
pub struct Settings {
    pub workspace: Workspace,
}

impl Settings {
    pub fn load(command_line_workspace: Option<&Path>) -> Result<Self> {
        let root = select_workspace(
            command_line_workspace.map(Path::to_path_buf),
            env::var_os("MISTY_ROOT").map(PathBuf::from),
            std::env::current_dir()
                .ok()
                .and_then(|path| Workspace::discover(&path)),
            default_workspace(),
        );
        Ok(Self {
            workspace: Workspace::from_root(root)?,
        })
    }
}

pub fn load_cli_environment(workspace: &Workspace, files: &[&str]) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    for (name, value) in crate::environment::read_selected_cli_files(workspace, files)? {
        if env::var_os(&name).is_none() {
            env::set_var(name, value);
        }
    }
    Ok(())
}

fn default_workspace() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("misty-org")
}

fn select_workspace(
    command_line: Option<PathBuf>,
    environment: Option<PathBuf>,
    discovered: Option<PathBuf>,
    fallback: PathBuf,
) -> PathBuf {
    command_line
        .or(environment)
        .or(discovered)
        .unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_precedence_is_stable() {
        let path = |name: &str| Some(PathBuf::from(name));
        assert_eq!(
            select_workspace(path("flag"), path("env"), path("found"), "home".into()),
            PathBuf::from("flag")
        );
        assert_eq!(
            select_workspace(None, path("env"), path("found"), "home".into()),
            PathBuf::from("env")
        );
        assert_eq!(
            select_workspace(None, None, path("found"), "home".into()),
            PathBuf::from("found")
        );
        assert_eq!(
            select_workspace(None, None, None, "home".into()),
            PathBuf::from("home")
        );
    }

    fn with_env<T>(values: &[(&str, Option<&str>)], run: impl FnOnce() -> T) -> T {
        crate::test_support::fake_tools();
        let _guard = crate::test_support::env_lock();
        let previous: Vec<(String, Option<std::ffi::OsString>)> = values
            .iter()
            .map(|(name, _)| (name.to_string(), std::env::var_os(name)))
            .collect();
        for (name, value) in values {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        for (name, value) in previous {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
        result.unwrap_or_else(|failure| std::panic::resume_unwind(failure))
    }

    fn workspace(root: &std::path::Path) -> Workspace {
        Workspace {
            root: root.to_path_buf(),
            misty: root.to_path_buf(),
            server: root.to_path_buf(),
            website: root.to_path_buf(),
            features: root.join("desktop/src/features"),
            cli: root.join("cli"),
            cloud: root.join("misty-cloud"),
        }
    }

    #[test]
    fn settings_load_the_named_workspace() {
        let folder = tempfile::tempdir().unwrap();
        let settings = Settings::load(Some(folder.path())).unwrap();
        assert_eq!(settings.workspace.misty, folder.path().join("misty"));
        let other = tempfile::tempdir().unwrap();
        let root = other.path().display().to_string();
        let settings = with_env(&[("MISTY_ROOT", Some(root.as_str()))], || {
            Settings::load(None).unwrap()
        });
        assert_eq!(settings.workspace.cloud, other.path().join("misty-cloud"));
        assert!(default_workspace().ends_with("misty-org"));
    }

    #[test]
    fn cli_environment_fills_only_unset_names() {
        let folder = tempfile::tempdir().unwrap();
        let workspace = workspace(folder.path());
        load_cli_environment(&workspace, &[]).unwrap();
        crate::artifacts::write_private(
            &workspace.cli.join(".env/common.env"),
            b"MISTY_DEPLOY_HOST=vps\nMISTY_DEV_SIGNING_IDENTITY=file\n",
        )
        .unwrap();
        with_env(
            &[
                ("MISTY_DEPLOY_HOST", None),
                ("MISTY_DEV_SIGNING_IDENTITY", Some("shell")),
            ],
            || {
                load_cli_environment(&workspace, &["common.env"]).unwrap();
                assert_eq!(env::var("MISTY_DEPLOY_HOST").unwrap(), "vps");
                assert_eq!(env::var("MISTY_DEV_SIGNING_IDENTITY").unwrap(), "shell");
            },
        );
        crate::artifacts::write_private(&workspace.cli.join(".env/other.env"), b"").unwrap();
        assert!(load_cli_environment(&workspace, &["common.env"]).is_err());
    }
}

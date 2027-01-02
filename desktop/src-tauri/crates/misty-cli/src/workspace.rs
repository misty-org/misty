use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

/// Where this crate is in misty.
pub(crate) const CLI: &str = "desktop/src-tauri/crates/misty-cli";

#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub misty: PathBuf,
    pub server: PathBuf,
    pub website: PathBuf,
    pub features: PathBuf,
    pub cli: PathBuf,
    pub cloud: PathBuf,
}

fn is_app(path: &Path) -> bool {
    path.join("desktop/src-tauri/tauri.conf.json").is_file()
}

impl Workspace {
    pub fn discover(start: &Path) -> Option<PathBuf> {
        start.ancestors().find_map(|path| {
            if is_app(path) {
                return Some(path.to_path_buf());
            }
            let sibling = path.join("misty");
            is_app(&sibling).then_some(sibling)
        })
    }

    pub fn from_root(root: PathBuf) -> Result<Self> {
        let absolute = if root.is_absolute() {
            root
        } else {
            std::env::current_dir()
                .context("could not read current directory")?
                .join(root)
        };
        let misty = Self::discover(&absolute).unwrap_or_else(|| absolute.join("misty"));
        let root = misty.parent().unwrap_or(&misty).to_path_buf();
        let sibling = |name: &str, marker: &str| {
            misty
                .ancestors()
                .map(|folder| folder.join(name))
                .find(|folder| folder.join(marker).is_file())
                .unwrap_or_else(|| root.join(name))
        };
        Ok(Self {
            features: misty.join("desktop/src/features"),
            cli: misty.join(CLI),
            server: sibling("misty-server", "go.mod"),
            website: root.join("misty-website"),
            cloud: root.join("misty-cloud"),
            misty,
            root,
        })
    }

    pub(crate) fn has_app(&self) -> bool {
        is_app(&self.misty)
    }

    pub fn ui(&self) -> PathBuf {
        self.root.join("misty-ui")
    }

    pub fn require_server(&self) -> Result<()> {
        if !self.server.join("go.mod").is_file() {
            bail!(
                "This needs misty-server beside this checkout, at {}. Clone it with: git clone https://github.com/misty-org/misty-server.git",
                self.server.display()
            );
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        for (path, label) in [
            (self.misty.join("package.json"), "Misty package.json"),
            (
                self.misty.join("desktop/src-tauri/tauri.conf.json"),
                "Misty native configuration",
            ),
            (self.cli.join("Cargo.toml"), "The misty command"),
        ] {
            if !path.is_file() {
                bail!("{label} was not found at {}", path.display());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(root: &Path, names: &[&str]) {
        for name in names {
            let file = root.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
    }

    #[test]
    fn finds_the_app_from_its_own_folders_and_from_the_command() {
        let temporary = tempfile::tempdir().unwrap();
        let checkout = temporary.path().join("misty");
        let cli = checkout.join(CLI);
        touch(
            &checkout,
            &[
                "package.json",
                "desktop/src-tauri/tauri.conf.json",
                "desktop/src/shared/schemas/index.ts",
            ],
        );
        touch(&cli, &["Cargo.toml", "src/main.rs"]);
        for path in [
            checkout.clone(),
            checkout.join("desktop/src/shared/schemas"),
            cli.clone(),
            cli.join("src"),
        ] {
            let workspace = Workspace::from_root(path).unwrap();
            workspace.validate().unwrap();
            assert_eq!(workspace.misty, checkout);
            assert_eq!(workspace.features, checkout.join("desktop/src/features"));
            assert_eq!(workspace.cli, cli);
            assert!(!workspace.server.exists());
        }
    }

    #[test]
    fn organization_root_resolves_the_product_checkout() {
        let temporary = tempfile::tempdir().unwrap();
        let workspace = Workspace::from_root(temporary.path().to_path_buf()).unwrap();
        assert_eq!(workspace.misty, temporary.path().join("misty"));
        assert_eq!(workspace.server, temporary.path().join("misty-server"));
        assert_eq!(workspace.cli, temporary.path().join("misty").join(CLI));
        assert!(workspace.require_server().is_err());
    }

    #[test]
    fn a_linked_worktree_finds_the_siblings_beside_the_main_checkout() {
        let temporary = tempfile::tempdir().unwrap();
        let worktree = temporary.path().join("misty/.worktrees/feature");
        touch(&worktree, &["desktop/src-tauri/tauri.conf.json"]);
        touch(temporary.path(), &["misty-server/go.mod"]);
        let workspace = Workspace::from_root(worktree.clone()).unwrap();
        assert_eq!(workspace.server, temporary.path().join("misty-server"));
        assert_eq!(workspace.cli, worktree.join(CLI));
        workspace.require_server().unwrap();
    }
}

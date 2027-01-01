use anyhow::Result;

use crate::{
    process::{npm, CommandSpec},
    workspace::Workspace,
};

pub fn dev(workspace: &Workspace) -> Result<()> {
    workspace.validate()?;
    eprintln!("Docs: part of the website, at /docs.");
    dev_command().run(&workspace.website)
}

fn dev_command() -> CommandSpec {
    CommandSpec::new(npm()).args(["run", "dev"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_uses_the_website_workspace_script() {
        let expected = if cfg!(windows) {
            "npm.cmd run dev"
        } else {
            "npm run dev"
        };
        assert_eq!(dev_command().display(), expected);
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

    fn checkout(fake: &crate::test_support::Fake) {
        fake.write("package.json", "{}");
        fake.write("desktop/src-tauri/tauri.conf.json", "{}");
        fake.write("cli/Cargo.toml", "");
    }

    #[test]
    fn dev_runs_the_website_which_serves_the_docs() {
        let fake = crate::test_support::Fake::new();
        let workspace = workspace(&fake.root);
        assert!(dev(&workspace).is_err());
        checkout(&fake);
        dev(&workspace).unwrap();
        assert_eq!(fake.calls(), ["npm run dev"]);
    }
}

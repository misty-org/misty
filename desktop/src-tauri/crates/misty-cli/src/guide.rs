mod build;
mod develop;
mod release;
mod tools;

use std::io::{self, IsTerminal};

use anyhow::{bail, Result};

use crate::{config::Settings, workspace::Workspace};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Build,
    RunApp,
    Server,
    Checks,
    Release,
    SetUp,
}

pub fn menu(settings: &Settings) -> Result<()> {
    guided(|| {
        let workspace = &settings.workspace;
        let choice = cliclack::select("What do you want to do?")
            .item(Choice::Build, "Build the app", "")
            .item(Choice::RunApp, "Run the app in development", "")
            .item(Choice::Server, "Manage the development server", "")
            .item(Choice::Checks, "Run checks", "")
            .item(Choice::Release, "Publish a release", "")
            .item(Choice::SetUp, "Set up this computer", "")
            .interact()?;
        match choice {
            Choice::Build => build::run(workspace),
            Choice::RunApp => develop::run_app(workspace),
            Choice::Server => develop::server(workspace),
            Choice::Checks => develop::checks(workspace),
            Choice::Release => release::run(workspace, false),
            Choice::SetUp => develop::set_up(workspace),
        }
    })
}

pub fn build(workspace: &Workspace) -> Result<()> {
    guided(|| build::run(workspace))
}

pub fn release(workspace: &Workspace, dry_run: bool) -> Result<()> {
    guided(|| release::run(workspace, dry_run))
}

fn guided(flow: impl FnOnce() -> Result<()>) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        bail!(
            "this step asks questions, so it needs a terminal; run `misty dev --help` for the rest"
        );
    }
    cliclack::intro("Misty")?;
    match flow() {
        Err(error) if interrupted(&error) => {
            cliclack::outro_cancel("Nothing else was changed.")?;
            Ok(())
        }
        Err(error) => {
            cliclack::outro_cancel("That step failed.")?;
            Err(error)
        }
        Ok(()) => Ok(()),
    }
}

fn interrupted(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .is_some_and(|error| error.kind() == io::ErrorKind::Interrupted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Fake;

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

    fn on_a_terminal() -> bool {
        io::stdin().is_terminal() && io::stdout().is_terminal()
    }

    #[test]
    fn guided_steps_need_a_terminal() {
        if on_a_terminal() {
            return;
        }
        let fake = Fake::new();
        let workspace = workspace(&fake.root);
        let settings = Settings {
            workspace: workspace.clone(),
        };
        for result in [
            menu(&settings),
            build(&workspace),
            release(&workspace, true),
            guided(|| Ok(())),
        ] {
            assert!(result.unwrap_err().to_string().contains("needs a terminal"));
        }
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn interruptions_are_told_apart_from_failures() {
        let interrupted_error =
            anyhow::Error::from(io::Error::new(io::ErrorKind::Interrupted, "ctrl-c"));
        assert!(interrupted(&interrupted_error));
        let other = anyhow::Error::from(io::Error::other("disk"));
        assert!(!interrupted(&other));
        assert!(!interrupted(&anyhow::anyhow!("plain")));
    }

    #[test]
    fn set_up_checks_tools_then_installs_the_desktop() {
        let fake = Fake::new();
        let workspace = workspace(&fake.root);
        assert!(develop::set_up(&workspace)
            .unwrap_err()
            .to_string()
            .contains("install what's listed above"));
        assert!(!fake.called("npm ci"));
        fake.answer("node---version", "v24.12.0\n");
        fake.answer("npm---version", "11.6.0\n");
        fake.write("package.json", "{}");
        fake.write("desktop/src-tauri/tauri.conf.json", "{}");
        fake.write("cli/Cargo.toml", "");
        develop::set_up(&workspace).unwrap();
        assert!(fake.called("npm ci"));
        assert!(fake.called("xcrun --show-sdk-path") || !cfg!(target_os = "macos"));
    }
}

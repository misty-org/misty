use anyhow::{bail, Result};
use clap::ValueEnum;

use crate::{
    process::{npm, CommandSpec},
    workspace::Workspace,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Platform {
    Ios,
    Android,
}

impl Platform {
    fn name(self) -> &'static str {
        match self {
            Platform::Ios => "ios",
            Platform::Android => "android",
        }
    }
}

/// Builds the phone app in misty/mobile, opens it and keeps its dev server running.
pub fn dev(workspace: &Workspace, platform: Platform, device: Option<&str>) -> Result<()> {
    let app = workspace.misty.join("mobile");
    if platform == Platform::Ios && !cfg!(target_os = "macos") {
        bail!("iOS builds need a Mac.");
    }
    if !app.join("node_modules").is_dir() {
        bail!("Install the phone app's packages first: npm ci in misty/mobile");
    }
    let mut command = CommandSpec::new(npm()).args(["run", platform.name()]);
    if let Some(device) = device {
        command = command.args(["--", "--device", device]);
    }
    command.run(&app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Fake;

    #[test]
    fn the_phone_apps_packages_come_first() {
        let fake = Fake::new();
        let workspace = Workspace {
            root: fake.root.clone(),
            misty: fake.root.clone(),
            server: fake.root.join("server"),
            website: fake.root.join("misty-website"),
            features: fake.root.join("desktop/src/features"),
            cli: fake.root.join("cli"),
            cloud: fake.root.join("misty-cloud"),
        };
        let error = dev(&workspace, Platform::Android, None).unwrap_err();
        assert!(error.to_string().contains("npm ci"));
    }
}

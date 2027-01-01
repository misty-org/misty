use crate::{
    environment,
    process::{npm, CommandSpec},
    workspace::Workspace,
};
use anyhow::{bail, Result};
use clap::{Args, ValueEnum};
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Component {
    All,
    Server,
    Desktop,
    Cloudflare,
}
#[derive(Debug, Args)]
pub struct Setup {
    #[arg(value_enum, default_value = "all")]
    pub component: Component,
    #[command(flatten)]
    cloudflare: crate::cloudflare::Options,
}
pub fn run(workspace: &Workspace, options: Setup) -> Result<()> {
    match options.component {
        Component::Cloudflare => crate::cloudflare::setup(workspace, options.cloudflare),
        Component::Desktop => desktop(workspace),
        Component::Server | Component::All => {
            environment::init(workspace)?;
            crate::server::initialize_development_secrets(workspace)?;
            let written = environment::prepare_policy(workspace, ask_owner)?;
            if !written.is_empty() {
                println!(
                    "Wrote {} under [server] in {}.",
                    written.join(", "),
                    environment::conf_path(workspace).display()
                );
            }
            println!("Server configuration prepared. Existing values and keys were preserved.");
            let problems = environment::problems(workspace)?;
            if !problems.is_empty() {
                println!("Still needed:");
                for problem in problems {
                    println!("- {problem}");
                }
                println!(
                    "Then: misty dev server up; misty dev doctor server; misty dev setup desktop"
                );
                return Ok(());
            }
            println!("Next: misty dev server up; misty dev doctor server");
            if matches!(options.component, Component::All) {
                environment::apply(workspace)?;
                crate::server::health(workspace)?;
                desktop(workspace)?;
            }
            Ok(())
        }
    }
}

fn ask_owner() -> Result<Option<String>> {
    use std::io::IsTerminal;
    if cfg!(test) || !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Ok(None);
    }
    let owner: String =
        cliclack::input("The server owner's email (leave blank to claim with a one-time code)")
            .required(false)
            .validate(|value: &String| {
                let trimmed = value.trim();
                if trimmed.is_empty()
                    || (trimmed.contains('@') && !trimmed.contains(char::is_whitespace))
                {
                    Ok(())
                } else {
                    Err("one email address, such as you@gmail.com, or leave blank")
                }
            })
            .interact()?;
    let trimmed = owner.trim();
    if trimmed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(trimmed.to_owned()))
    }
}

pub fn desktop(workspace: &Workspace) -> Result<()> {
    install_desktop_dependencies(workspace)
}

fn install_desktop_dependencies(workspace: &Workspace) -> Result<()> {
    workspace.validate()?;
    let version = CommandSpec::new("node")
        .arg("--version")
        .capture(&workspace.misty)?;
    if !crate::diagnostics::version_at_least(&version, 24, 12) {
        bail!(
            "Misty requires Node.js 24.12 or newer; found {}",
            version.trim()
        );
    }
    CommandSpec::new(npm()).args(["ci"]).run(&workspace.misty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Command {
        #[command(flatten)]
        setup: Setup,
    }

    #[test]
    fn cloudflare_setup_is_development_only() {
        Command::try_parse_from(["setup", "cloudflare"]).unwrap();
        assert!(Command::try_parse_from(["setup", "cloudflare", "--target", "prod"]).is_err());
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

    fn checkout(fake: &crate::test_support::Fake) {
        fake.write("package.json", "{}");
        fake.write("desktop/src-tauri/tauri.conf.json", "{}");
        fake.write("cli/Cargo.toml", "");
    }

    const CLEARED: [(&str, Option<&str>); 4] = [
        ("CLOUDFLARE_API_TOKEN", None),
        ("CLOUDFLARE_ACCOUNT_ID", None),
        ("CLOUDFLARE_ZONE_ID", None),
        ("CLOUDFLARE_TUNNEL_TOKEN", None),
    ];

    fn setup(arguments: &[&str]) -> Setup {
        let mut all = vec!["setup"];
        all.extend_from_slice(arguments);
        Command::try_parse_from(all).unwrap().setup
    }

    #[test]
    fn server_setup_prepares_settings_and_points_at_cloudflare() {
        let fake = crate::test_support::Fake::new();
        let workspace = workspace(&fake.root);
        environment::init(&workspace).unwrap();
        environment::set_policy(&workspace, "MISTY_URL", "api.example.com").unwrap();
        crate::artifacts::write_private(
            &environment::root(&workspace).join("runtime.env"),
            b"MISTY_OWNER_EMAIL=owner@example.com\nMISTY_OPEN_SIGNUP=0\nMISTY_OPERATOR_TOKEN=operator-fixture\n",
        )
        .unwrap();
        with_env(&CLEARED, || {
            run(&workspace, setup(&["server"])).unwrap();
            run(&workspace, setup(&[])).unwrap();
        });
        let values = environment::read(&workspace).unwrap();
        assert!(values.contains_key("LIVEKIT_API_SECRET"));
        assert!(!fake.called("npm ci"));
        let policy = environment::policy(&workspace);
        for (name, value) in [
            ("MISTY_URL", "api.example.com"),
            ("MISTY_OWNER_EMAIL", "owner@example.com"),
            ("MISTY_OPEN_SIGNUP", "off"),
            ("MISTY_EMAIL", "off"),
            ("MISTY_SIGNUP_LIMITS", "unlimited"),
            ("MISTY_SPACE_LEVELS", "unlimited"),
            ("MISTY_MIN_APP_VERSION", "0.0.0"),
        ] {
            assert_eq!(policy[name], value, "{name}");
        }
        assert!(!policy.contains_key("MISTY_EMAIL_FROM"));
        assert_eq!(values["MISTY_OPERATOR_TOKEN"], "operator-fixture");
        assert!(environment::problems(&workspace)
            .unwrap()
            .iter()
            .any(|problem| problem.contains("runtime.env is left over")));
    }

    #[test]
    fn server_setup_leaves_the_owner_to_the_person_when_nobody_named_one() {
        let fake = crate::test_support::Fake::new();
        let workspace = workspace(&fake.root);
        with_env(&CLEARED, || run(&workspace, setup(&["server"])).unwrap());
        let policy = environment::policy(&workspace);
        assert!(!policy.contains_key("MISTY_OWNER_EMAIL"));
        assert!(!policy.contains_key("MISTY_URL"));
        assert_eq!(policy["MISTY_OPEN_SIGNUP"], "on");
        let problems = environment::problems(&workspace).unwrap();
        assert!(!problems
            .iter()
            .any(|problem| problem.starts_with("MISTY_OWNER_EMAIL")));
        assert!(problems
            .iter()
            .any(|problem| problem.starts_with("MISTY_URL is missing")));
    }

    #[test]
    fn full_setup_checks_the_server_and_installs_the_desktop() {
        let fake = crate::test_support::Fake::new();
        checkout(&fake);
        let workspace = workspace(&fake.root);
        environment::init(&workspace).unwrap();
        environment::configure_for_tests(&workspace);
        fake.answer(
            "docker-compose---file",
            "{\"Service\":\"postgres\",\"State\":\"running\",\"Health\":\"healthy\"}\n{\"Service\":\"misty-api\",\"State\":\"running\",\"Health\":\"healthy\"}\n{\"Service\":\"tunnel\",\"State\":\"running\",\"Health\":\"healthy\"}\n",
        );
        fake.answer("node---version", "v24.12.0\n");
        let names: Vec<String> = environment::read(&workspace).unwrap().into_keys().collect();
        let mut cleared: Vec<(&str, Option<&str>)> =
            names.iter().map(|name| (name.as_str(), None)).collect();
        cleared.push(("LIVEKIT_API_SECRET", None));
        with_env(&cleared, || {
            run(&workspace, setup(&["all"])).unwrap();
            assert_eq!(
                std::env::var("CLOUDFLARE_TUNNEL_TOKEN").unwrap(),
                "fixture-tunnel"
            );
        });
        assert!(fake.called("npm ci"));
    }

    #[test]
    fn the_desktop_needs_a_recent_node() {
        let fake = crate::test_support::Fake::new();
        let workspace = workspace(&fake.root);
        assert!(run(&workspace, setup(&["desktop"])).is_err());
        checkout(&fake);
        fake.answer("node---version", "v22.1.0\n");
        let failure = run(&workspace, setup(&["desktop"]))
            .unwrap_err()
            .to_string();
        assert!(failure.contains("24.12"));
        fake.answer("node---version", "v25.0.0\n");
        desktop(&workspace).unwrap();
        assert!(fake.called("npm ci"));
    }

    #[test]
    fn cloudflare_setup_needs_credentials_before_asking_cloudflare() {
        let fake = crate::test_support::Fake::new();
        let workspace = workspace(&fake.root);
        let arguments = ["cloudflare", "--hostname", "api.example.com"];
        with_env(&CLEARED, || {
            let failure = run(&workspace, setup(&arguments)).unwrap_err().to_string();
            assert!(failure.contains("CLOUDFLARE_API_TOKEN"));
        });
        with_env(&[("CLOUDFLARE_API_TOKEN", Some("token"))], || {
            let failure = run(&workspace, setup(&arguments)).unwrap_err().to_string();
            assert!(failure.contains("Cloudflare response"), "{failure}");
        });
        for retired in ["--account", "--zone"] {
            let arguments = [
                "setup",
                "cloudflare",
                retired,
                "0123456789abcdef0123456789abcdef",
            ];
            assert!(Command::try_parse_from(arguments).is_err());
        }
    }
}

use crate::{environment, process::CommandSpec, workspace::Workspace};
use anyhow::{bail, Result};
use clap::{Args, ValueEnum};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Target {
    All,
    Server,
    Desktop,
    Cloudflare,
    Release,
}
#[derive(Debug, Args)]
pub struct Doctor {
    #[arg(value_enum, default_value = "all")]
    pub target: Target,
    #[arg(long)]
    pub json: bool,
    /// Create missing local environment files, secrets and settings without overwriting any.
    #[arg(long)]
    pub fix: bool,
}
#[derive(Serialize)]
struct Finding {
    check: String,
    status: &'static str,
    detail: String,
    next: String,
}
fn record(findings: &mut Vec<Finding>, name: &str, result: Result<()>, next: &str) {
    let (status, detail) = match result {
        Ok(()) => ("ready", String::new()),
        Err(e) => ("needs attention", format!("{e}")),
    };
    findings.push(Finding {
        check: name.into(),
        status,
        detail,
        next: next.into(),
    });
}
pub fn run(workspace: &Workspace, options: Doctor) -> Result<()> {
    if options.fix {
        if options.json {
            bail!("run --fix separately from --json");
        }
        if !matches!(options.target, Target::All | Target::Server) {
            bail!("--fix supports server environment repairs only");
        }
        environment::init(workspace)?;
        crate::server::initialize_development_secrets(workspace)?;
        environment::prepare_policy(workspace, || Ok(None))?;
    }
    let mut findings = Vec::new();
    record(
        &mut findings,
        "workspace",
        workspace.validate(),
        "Run from the Misty checkout",
    );
    if matches!(options.target, Target::All | Target::Server) {
        record(
            &mut findings,
            "Docker daemon",
            CommandSpec::new("docker")
                .args(["info", "--format", "{{.ServerVersion}}"])
                .capture(&workspace.misty)
                .map(|_| ()),
            "Start Docker Desktop or the Docker daemon",
        );
        record(
            &mut findings,
            "Docker Compose",
            CommandSpec::new("docker")
                .args(["compose", "version", "--short"])
                .capture(&workspace.misty)
                .and_then(|v| {
                    if !v.trim_start_matches('v').starts_with("2.") {
                        bail!("Docker Compose v2 required");
                    }
                    Ok(())
                }),
            "Install Docker Compose v2",
        );
        record(
            &mut findings,
            "server environment",
            environment::validate(workspace).and_then(|_| environment::apply(workspace)),
            "misty dev setup server; misty dev setup cloudflare --hostname <api hostname> --apply",
        );
        record(
            &mut findings,
            "development keys",
            crate::server::validate_development_secrets(workspace),
            "misty dev setup server",
        );
        if let Some(note) = crate::server::old_database_password(workspace) {
            findings.push(Finding {
                check: "development database".into(),
                status: "ready",
                detail: note,
                next: "Rotate it when it suits you".into(),
            });
        }
        record(
            &mut findings,
            "host ports",
            crate::server::ports(workspace),
            "Stop whatever holds the port, or change it in misty.conf [server] or the settings folder",
        );
        record(
            &mut findings,
            "containers",
            crate::server::health(workspace),
            "misty dev server up; misty dev server status",
        );
    }
    if matches!(options.target, Target::All | Target::Desktop) {
        for (name, args) in [
            ("node", vec!["--version"]),
            ("npm", vec!["--version"]),
            ("rustc", vec!["--version"]),
            ("cargo", vec!["--version"]),
        ] {
            record(
                &mut findings,
                name,
                CommandSpec::new(if name == "npm" {
                    crate::process::npm()
                } else {
                    name
                })
                .args(args)
                .capture(&workspace.misty)
                .and_then(|version| {
                    if name == "node" && !version_at_least(&version, 24, 12) {
                        bail!("Node 24.12 or newer required");
                    }
                    if name == "npm" && !version_at_least(&version, 11, 0) {
                        bail!("npm 11 or newer required");
                    }
                    Ok(())
                }),
                "Install the toolchain listed in README.md, then misty dev setup desktop",
            );
        }
        record(
            &mut findings,
            "leftover app settings",
            environment::client_problems(workspace).and_then(|problems| {
                if problems.is_empty() {
                    Ok(())
                } else {
                    bail!("{}", problems.join("\n  "))
                }
            }),
            "Delete what's left over in .env/client and misty.conf's [client]",
        );
        #[cfg(target_os = "macos")]
        record(
            &mut findings,
            "Xcode",
            CommandSpec::new("xcodebuild")
                .arg("-version")
                .capture(&workspace.misty)
                .map(|_| ()),
            "Install Xcode and select its developer directory",
        );
    }
    if options.target == Target::Cloudflare {
        record(
            &mut findings,
            "Cloudflare configuration",
            crate::cloudflare::check(workspace),
            "misty dev setup cloudflare",
        );
    }
    if options.target == Target::Cloudflare {
        record(
            &mut findings,
            "public API health",
            crate::cloudflare::public_health(workspace),
            "misty dev server up; verify tunnel and DNS configuration",
        );
    }
    if options.json {
        println!("{}", serde_json::to_string_pretty(&findings)?);
    } else {
        for f in &findings {
            println!("{:<24} {}", f.check, f.status);
            if !f.detail.is_empty() {
                println!("  {}\n  Next: {}", f.detail, f.next);
            }
        }
    }
    if findings.iter().any(|f| f.status != "ready") {
        bail!("doctor found issues requiring attention");
    }
    Ok(())
}

pub(crate) fn version_at_least(version: &str, major: u32, minor: u32) -> bool {
    let mut parts = version.trim().trim_start_matches('v').split('.');
    let found = (
        parts
            .next()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0),
        parts
            .next()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0),
    );
    found >= (major, minor)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_minimum_tool_versions() {
        assert!(!version_at_least("v24.11.9", 24, 12));
        assert!(version_at_least("v24.12.0", 24, 12));
        assert!(version_at_least("v25.0.0", 24, 12));
        assert!(!version_at_least("unknown", 24, 12));
    }

    use std::{
        panic::{self, AssertUnwindSafe},
        path::Path,
    };

    use crate::test_support::{self, Fake};

    fn workspace(root: &Path) -> Workspace {
        Workspace {
            root: root.to_path_buf(),
            misty: root.to_path_buf(),
            server: root.to_path_buf(),
            website: root.join("misty-website"),
            features: root.join("desktop/src/features"),
            cli: root.join("cli"),
            cloud: root.join("misty-cloud"),
        }
    }

    fn doctor(fake: &Fake, target: Target, json: bool, fix: bool) -> Result<()> {
        test_support::fake_tools();
        let _guard = test_support::env_lock();
        let names = ["CLOUDFLARE_API_TOKEN", "MISTY_URL"];
        let previous: Vec<_> = names.iter().map(std::env::var_os).collect();
        for name in names {
            std::env::remove_var(name);
        }
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            run(&workspace(&fake.root), Doctor { target, json, fix })
        }));
        for (name, value) in names.iter().zip(previous) {
            if let Some(value) = value {
                std::env::set_var(name, value);
            }
        }
        result.unwrap_or_else(|failure| panic::resume_unwind(failure))
    }

    #[test]
    fn doctor_reports_what_needs_attention() {
        let fake = Fake::new();
        fake.answer("docker-compose-version", "v2.29.1\n");
        fake.answer("node---version", "v24.12.0\n");
        fake.answer("npm---version", "11.2.0\n");
        let failure = doctor(&fake, Target::Server, true, false).unwrap_err();
        assert!(failure.to_string().contains("doctor found issues"));
        assert!(fake.called("docker info --format {{.ServerVersion}}"));
        assert!(fake.called("docker compose version --short"));
        assert!(fake.called("docker compose --file compose.dev.yml ps --all --format json"));

        assert!(doctor(&fake, Target::Desktop, false, false).is_err());
        assert!(fake.called("node --version"));
        assert!(fake.called("npm --version"));
        assert!(fake.called("cargo --version"));

        fake.answer("node---version", "v20.0.0\n");
        fake.answer("npm---version", "10.0.0\n");
        fake.answer("docker-compose-version", "1.29.0\n");
        assert!(doctor(&fake, Target::All, false, false).is_err());
        assert!(doctor(&fake, Target::Cloudflare, true, false).is_err());
    }

    #[test]
    fn doctor_fix_repairs_only_the_server_settings() {
        let fake = Fake::new();
        assert!(doctor(&fake, Target::Server, true, true)
            .unwrap_err()
            .to_string()
            .contains("--json"));
        assert!(doctor(&fake, Target::Desktop, false, true)
            .unwrap_err()
            .to_string()
            .contains("server environment"));
        assert!(doctor(&fake, Target::Server, false, true).is_err());
        let values = environment::read(&workspace(&fake.root)).unwrap();
        assert!(values.contains_key("LIVEKIT_API_SECRET"));
        assert!(values.contains_key("MISTY_OPERATOR_TOKEN"));
    }
}

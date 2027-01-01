use super::*;

#[test]
fn parses_the_stable_command_surface() {
    for arguments in [
        vec!["misty"],
        vec!["misty", "build"],
        vec!["misty", "release"],
        vec!["misty", "release", "--dry-run"],
        vec!["misty", "doctor"],
        vec!["misty", "env", "init"],
        vec!["misty", "env", "status"],
        vec!["misty", "check", "all"],
        vec!["misty", "check", "app"],
        vec!["misty", "check", "server"],
        vec!["misty", "check", "website"],
        vec!["misty", "check", "features"],
        vec!["misty", "check", "cli"],
        vec!["misty", "desktop", "dev", "--route", "/spaces/demo"],
        vec!["misty", "desktop", "clean", "--apply"],
        vec!["misty", "mobile", "dev", "ios"],
        vec!["misty", "mobile", "dev", "android"],
        vec!["misty", "desktop", "icons", "sync"],
        vec!["misty", "website", "dev"],
        vec!["misty", "server", "up", "--no-build"],
        vec!["misty", "server", "url"],
        vec!["misty", "server", "down", "--volumes"],
        vec!["misty", "server", "r2", "configure-cors", "--apply"],
        vec!["misty", "server", "test"],
        vec![
            "misty",
            "server",
            "test",
            "--isolated",
            "./test/...",
            "-run",
            "Name",
        ],
        vec!["misty", "server", "goose", "status"],
        vec!["misty", "server", "stack-test"],
        vec!["misty", "server", "reports"],
        vec![
            "misty", "server", "reports", "--status", "all", "--space", "space_1", "--before",
            "42", "--limit", "100",
        ],
        vec![
            "misty",
            "server",
            "reports",
            "settle",
            "report_1",
            "dismissed",
            "--ssh",
            "misty-vps",
        ],
        vec![
            "misty",
            "server",
            "reports",
            "--ssh",
            "misty-vps",
            "download",
            "report_1",
            "attachment_1",
            "--output",
            "evidence",
        ],
        vec!["misty", "login", "--server", "https://cloud.misty.example"],
        vec!["misty", "logout"],
        vec!["misty", "logout", "--server", "https://cloud.misty.example"],
        vec!["misty", "hook", "install"],
        vec!["misty", "hook", "pre-commit"],
        vec![
            "misty",
            "hook",
            "pre-push",
            "origin",
            "git@github.com:misty-org/misty.git",
        ],
        vec!["misty", "hook", "run", "frontend", "scripts"],
    ] {
        Cli::try_parse_from(arguments).unwrap();
    }
    for arguments in [
        vec!["misty", "env", "init", "prod"],
        vec!["misty", "server", "prod", "up"],
        vec!["misty", "server", "staging", "up"],
        vec!["misty", "server", "release", "0.1.0"],
        vec!["misty", "server", "worker", "generate-secrets"],
        vec!["misty", "server", "deploy"],
        vec!["misty", "server", "reports", "--status", "closed"],
        vec!["misty", "server", "reports", "--limit", "101"],
        vec!["misty", "server", "reports", "--before", "0"],
        vec!["misty", "server", "reports", "settle", "report_1"],
        vec!["misty", "server", "reports", "settle", "report_1", "open"],
        vec!["misty", "server", "reports", "download", "report_1"],
        vec!["misty", "login"],
        vec!["misty", "setup", "cloudflare", "--target", "prod"],
        vec!["misty", "release", "publish", "0.1.0"],
    ] {
        assert!(Cli::try_parse_from(arguments).is_err());
    }
}

#[test]
fn destructive_flags_are_never_implicit() {
    let down = Cli::try_parse_from(["misty", "server", "down"]).unwrap();
    let Some(Command::Server(server)) = down.command else {
        panic!("expected server command");
    };
    assert!(matches!(
        server.command,
        ServerCommand::Down { volumes: false }
    ));

    let cors = Cli::try_parse_from(["misty", "server", "r2", "configure-cors"]).unwrap();
    let Some(Command::Server(server)) = cors.command else {
        panic!("expected server command");
    };
    assert!(matches!(
        server.command,
        ServerCommand::R2 {
            command: R2Command::ConfigureCors { apply: false }
        }
    ));
}

mod dispatching {
    use super::*;
    use crate::{
        test_support::{git_in, init_repo, Fake},
        workspace::Workspace,
    };
    use std::fs;

    struct Org {
        _base: tempfile::TempDir,
        settings: Settings,
        misty: Fake,
        cli: Fake,
    }

    fn org() -> Org {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().canonicalize().unwrap();
        let misty = Fake::at(&root.join("misty"));
        misty.write("package.json", "{}");
        misty.write("desktop/src-tauri/tauri.conf.json", "{}");
        fs::create_dir_all(misty.path("desktop/src/features")).unwrap();
        let cli = Fake::at(&root.join("misty").join(crate::workspace::CLI));
        cli.write("Cargo.toml", "");
        let workspace = Workspace::from_root(root.join("misty")).unwrap();
        Org {
            _base: base,
            settings: Settings { workspace },
            misty,
            cli,
        }
    }

    fn run(org: &Org, arguments: &[&str]) -> Result<()> {
        let mut all = vec!["misty"];
        all.extend_from_slice(arguments);
        dispatch(Cli::try_parse_from(all).unwrap(), org.settings.clone())
    }

    #[test]
    fn check_commands_reach_their_checks() {
        let org = org();
        run(&org, &["check", "cli"]).unwrap();
        assert!(org.cli.called("cargo test --all-targets --locked"));
        run(&org, &["check", "scripts"]).unwrap();
        run(&org, &["check", "features"]).unwrap();
        assert_eq!(
            org.misty.calls(),
            ["npm run test:scripts", "npm test -- desktop/src/features",]
        );
        assert!(Cli::try_parse_from(["misty", "check", "docs"]).is_err());
        assert!(run(&org, &["check", "go-sizes"])
            .unwrap_err()
            .to_string()
            .contains("misty-server"));
        assert!(run(&org, &["check", "server"]).is_err());
    }

    #[test]
    fn release_doctor_takes_text_only() {
        let org = org();
        for flag in ["--json", "--fix"] {
            let error = run(&org, &["doctor", "release", flag])
                .unwrap_err()
                .to_string();
            assert!(error.contains("text diagnostics only"), "{flag}");
        }
    }

    #[test]
    fn hooks_and_server_commands_check_what_they_need_first() {
        let org = org();
        let message = org
            .cli
            .write("COMMIT_EDITMSG", "fix(cli): dispatch hooks\n");
        run(&org, &["hook", "commit-msg", message.to_str().unwrap()]).unwrap();
        org.cli.write("COMMIT_EDITMSG", "dispatch hooks\n");
        assert!(run(&org, &["hook", "commit-msg", message.to_str().unwrap()],).is_err());
        let error = run(&org, &["server", "test"]).unwrap_err().to_string();
        assert!(error.contains("This needs misty-server"));
        let error = run(&org, &["server", "reports"]).unwrap_err().to_string();
        assert!(error.contains("MISTY_OPERATOR_TOKEN is missing"), "{error}");
        run(&org, &["env", "describe"]).unwrap();
    }

    #[test]
    fn hook_install_reaches_the_checkouts() {
        let org = org();
        init_repo(&org.misty.root);
        run(&org, &["hook", "install"]).unwrap();
        assert!(org.misty.path(".git/hooks/pre-push").is_file());
        assert!(git_in(&org.misty.root, &["config", "--list"]).contains("user.name"));
    }

    #[test]
    fn each_command_loads_only_the_settings_it_reads() {
        let org = org();
        for arguments in [
            vec!["misty", "env", "status"],
            vec!["misty", "hook", "plan"],
            vec!["misty", "cloud", "metrics"],
            vec!["misty", "logout"],
            vec!["misty", "setup", "cloudflare"],
            vec!["misty", "setup"],
            vec!["misty", "doctor", "release"],
            vec!["misty", "doctor", "cloudflare"],
            vec!["misty", "doctor"],
            vec!["misty", "release", "--dry-run"],
            vec!["misty", "build"],
            vec!["misty", "desktop", "clean"],
            vec!["misty", "server", "test"],
            vec!["misty", "server", "goose", "status"],
            vec!["misty", "server", "stack-test"],
            vec!["misty", "server", "reports"],
            vec!["misty", "check", "cli"],
            vec!["misty", "website", "dev"],
        ] {
            let command = Cli::try_parse_from(&arguments).unwrap().command.unwrap();
            crate::cli::dispatch::load_command_environment(&command, &org.settings)
                .unwrap_or_else(|error| panic!("{arguments:?}: {error:#}"));
        }
    }

    #[test]
    fn rust_targets_and_checkout_status_are_reported() {
        let org = org();
        let targets = if cfg!(target_os = "macos") {
            "aarch64-apple-darwin\nx86_64-apple-darwin\nx86_64-pc-windows-msvc\naarch64-pc-windows-msvc\n"
        } else {
            "x86_64-pc-windows-msvc\n"
        };
        org.misty.answer("rustup-target-list", targets);
        verify_rust_targets(&org.settings).unwrap();
        if cfg!(any(target_os = "macos", windows)) {
            org.misty
                .answer("rustup-target-list", "aarch64-apple-darwin\n");
            assert!(verify_rust_targets(&org.settings)
                .unwrap_err()
                .to_string()
                .contains("missing Rust release targets"));
        }
        init_repo(&org.misty.root);
        report_repository_status(&org.settings).unwrap();
        fs::remove_dir_all(org.misty.path(".git")).unwrap();
        assert!(report_repository_status(&org.settings).is_err());
    }
}

use super::*;

#[test]
fn misty_change_selection_covers_configuration_helper_crates_and_the_dev_runner() {
    let plan = |paths: &[&str]| app::suites_for(paths.iter().copied());
    assert!(plan(&["README.md"]).is_empty());
    for shared in ["sdk/misty-live/src/room/index.ts", "core/wireFields.ts"] {
        assert_eq!(plan(&[shared]), ["scripts", "frontend", "runtime", "phone"]);
    }
    assert_eq!(
        plan(&["desktop/src/features/example.ts"]),
        ["scripts", "frontend"]
    );
    assert_eq!(plan(&["tsconfig.app.json"]), ["scripts", "frontend"]);
    assert_eq!(
        plan(&["desktop/src-tauri/crates/documents/worker/Cargo.toml"]),
        ["rust-desktop"]
    );
    assert_eq!(plan(&["rust-toolchain.toml"]), ["rust-desktop", "cli"]);
    assert_eq!(plan(&["mobile/src/App.tsx"]), ["phone"]);
    assert_eq!(plan(&["scripts/tauri.ts"]), ["scripts"]);
    assert_eq!(plan(&["packaging/desktop/Info.plist"]), ["scripts"]);
    assert_eq!(
        plan(&["desktop/src/a.ts", "desktop/src-tauri/b.rs"]),
        ["scripts", "rust-desktop", "frontend"]
    );
}

#[test]
fn a_new_branch_pushes_every_server_suite_and_a_deletion_none() {
    let root = std::path::Path::new(".");
    let sha = "1".repeat(40);
    let zero = "0".repeat(40);
    assert_eq!(
        server::pushed_suites(root, &format!("refs/heads/a {sha} refs/heads/a {zero}\n")),
        server::ALL
    );
    assert_eq!(
        server::pushed_suites(root, &format!("(delete) {zero} refs/heads/a {sha}\n")),
        ["secrets"]
    );
}

#[test]
fn server_cloud_and_website_select_their_suites() {
    assert_eq!(server::suites_for(["internal/x.go"]), ["go"]);
    assert_eq!(
        server::suites_for(["test/collab/server/main.go", "internal/collab/rooms.go"]),
        ["go", "collab-runtime"]
    );
    assert_eq!(
        server::suites_for(["test/collab/rooms/presence.test.ts"]),
        ["collab-runtime"]
    );
    assert!(server::suites_for(["README.md"]).is_empty());
    assert_eq!(cloud::suites_for(["cmd/misty-metrics/main.go"]), ["go"]);
    assert_eq!(cloud::suites_for(["go.sum"]), ["go"]);
    assert_eq!(cloud::suites_for(["cli/src/main.rs"]), ["cli"]);
    assert!(cloud::suites_for(["deploy/billing/compose.yml"]).is_empty());
    assert!(cloud::suites_for(["README.md"]).is_empty());
    assert_eq!(website::suites_for(["index.html"]), ["web"]);
    assert_eq!(website::suites_for(["tsconfig.node.json"]), ["web"]);
    assert!(website::suites_for(["README.md"]).is_empty());
}

#[test]
fn website_docs_and_ui_select_their_suites() {
    assert_eq!(
        website::suites_for(["src/docs/content/reference/index.md"]),
        ["web"]
    );
    assert_eq!(website::suites_for(["scripts/docs/sources.json"]), ["web"]);
    assert_eq!(ui::suites_for(["DESIGN.md"]), ["test"]);
    assert_eq!(
        ui::suites_for(["desktop/src/layout/DocsLayout.tsx"]),
        ["test"]
    );
    assert!(ui::suites_for(["README.md"]).is_empty());
}

#[test]
fn all_expands_per_repository() {
    assert_eq!(Repo::App.expand("all"), app::ALL);
    assert_eq!(Repo::App.expand("release"), ["release"]);
    assert_eq!(app::RELEASE.last(), Some(&"cli"));
    assert_eq!(
        Repo::Server.expand("all"),
        ["secrets", "go", "collab-runtime"]
    );
    assert_eq!(Repo::Server.expand("go"), ["go"]);
}

#[test]
fn repositories_are_told_apart_by_their_layout() {
    let directory = tempfile::tempdir().unwrap();
    let make = |name: &str, files: &[&str]| {
        let root = directory.path().join(name);
        for file in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        root
    };
    let app = make(
        "misty",
        &["desktop/src-tauri/tauri.conf.json", "core/package.json"],
    );
    let server = make("misty-server", &["cmd/misty-server/main.go"]);
    let cloud = make("misty-cloud", &["cmd/misty-cloud/main.go"]);
    let website = make("misty-website", &["vite.config.ts", "index.html"]);
    assert_eq!(Repo::detect(&app).unwrap(), Repo::App);
    assert_eq!(Repo::detect(&server).unwrap(), Repo::Server);
    assert_eq!(Repo::detect(&cloud).unwrap(), Repo::Cloud);
    assert_eq!(Repo::detect(&website).unwrap(), Repo::Website);
    let ui = make("misty-ui", &["DESIGN.md", "desktop/src/index.ts"]);
    assert_eq!(Repo::detect(&ui).unwrap(), Repo::Ui);
    assert!(Repo::detect(directory.path()).is_err());
}

#[test]
fn installed_hooks_call_back_into_this_binary() {
    let script = hook_script(Path::new("/opt/it's/misty"), &[], "pre-push", " \"$@\"");
    assert!(script.starts_with("#!/bin/sh\n"));
    assert!(script.ends_with("exec '/opt/it'\\''s/misty' hook pre-push \"$@\"\n"));
}

#[test]
fn a_commit_refuses_to_validate_unstaged_code_instead_of_the_staged_snapshot() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let git = |arguments: &[&str]| {
        CommandSpec::new("git")
            .args(arguments)
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .capture(root)
            .unwrap();
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "user.email", "test@example.invalid"]);
    fs::write(root.join("fixture"), "original").unwrap();
    git(&["add", "fixture"]);
    git(&["-c", "core.hooksPath=/dev/null", "commit", "-qm", "fixture"]);
    fs::write(root.join("fixture"), "staged").unwrap();
    git(&["add", "fixture"]);
    assert!(require_staged_snapshot(root).is_ok());
    fs::write(root.join("fixture"), "different working tree").unwrap();
    let error = require_staged_snapshot(root).unwrap_err().to_string();
    assert!(error.contains("tests match the staged snapshot"));
}

#[test]
fn the_command_is_checked_only_when_its_rust_changes() {
    assert_eq!(
        app::suites_for(["desktop/src-tauri/crates/misty-cli/src/hooks/app.rs"]),
        ["cli"]
    );
    assert_eq!(
        app::suites_for(["desktop/src-tauri/crates/misty-cli/Cargo.lock"]),
        ["cli"]
    );
    assert!(app::suites_for(["desktop/src-tauri/crates/misty-cli/README.md"]).is_empty());
    assert!(app::ALL.contains(&"cli") && app::RELEASE.contains(&"cli"));
}

#[test]
fn commit_subjects_follow_conventional_commits_with_a_scope() {
    for subject in [
        "feat(calls): end a call left with one person after five minutes",
        "fix(bu-bench): find the engine's agent by engine and run in dev/bench",
        "refactor(ui)!: drop BrandIcon for Mark",
        "docs(self-hosting): one root secret, and cloudflare.env needs only the token",
        "Merge branch 'main' into feature",
        "Revert \"feat(ui): column view\"",
        "fixup! feat(cli): commit hooks",
    ] {
        assert_eq!(commit_message::check(subject), Ok(()), "{subject}");
    }
    for subject in [
        "Misty's Lab as its own module",
        "feat: website apps and app pages",
        "feature(ui): grouped rows",
        "feat(UI): grouped rows",
        "feat(ui) grouped rows",
        "feat(ui):",
        "feat(ui): grouped rows.",
        "feat(): grouped rows",
    ] {
        assert!(commit_message::check(subject).is_err(), "{subject}");
    }
}

#[test]
fn the_subject_is_the_first_line_git_keeps() {
    let message = "# Please enter the commit message\n\nfix(cli): read the subject\n\nbody\n";
    assert_eq!(
        commit_message::subject_of(message),
        Some("fix(cli): read the subject")
    );
    assert_eq!(commit_message::subject_of("# only comments\n\n"), None);
}

#[test]
fn installed_commit_msg_hooks_pass_the_message_file() {
    let script = hook_script(
        Path::new("/usr/local/bin/misty"),
        &[],
        "commit-msg",
        " \"$1\"",
    );
    assert!(script.ends_with("exec '/usr/local/bin/misty' hook commit-msg \"$1\"\n"));
    // Misty's own program becomes `misty` by its first word.
    let script = hook_script(Path::new("/a/misty-agents"), &["misty"], "pre-commit", "");
    assert!(script.ends_with("exec '/a/misty-agents' misty hook pre-commit\n"));
}

mod with_fakes {
    use super::*;
    use crate::test_support::{commit_all, git_in, init_repo, keeping_env, Fake, SERVER_TEST_ENV};

    struct Checkout {
        _base: tempfile::TempDir,
        fake: Fake,
    }

    impl Checkout {
        fn root(&self) -> &Path {
            &self.fake.root
        }

        fn stage(&self, path: &str, text: &str) {
            self.fake.write(path, text);
            self.fake.git(&["add", path]);
        }

        fn sibling(&self, name: &str) -> PathBuf {
            self.root().parent().unwrap().join(name)
        }
    }

    fn checkout(name: &str, files: &[&str]) -> Checkout {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().canonicalize().unwrap().join(name);
        let fake = Fake::at(&root);
        init_repo(&root);
        fake.write("README.md", "readme\n");
        for file in files {
            fake.write(file, "x\n");
        }
        commit_all(&root, "start");
        Checkout { _base: base, fake }
    }

    fn server_checkout() -> Checkout {
        let checkout = checkout(
            "misty-server",
            &[
                "go.mod",
                "test/collab/package.json",
                "scripts/check_public_history.py",
            ],
        );
        checkout
            .fake
            .write(".misty/bin/goose", "#!/bin/sh\nexit 0\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                checkout.fake.path(".misty/bin/goose"),
                fs::Permissions::from_mode(0o755),
            )
            .unwrap();
        }
        checkout.fake.write(
            "scripts/check_public_history.py",
            "import sys\nsys.exit(0)\n",
        );
        commit_all(checkout.root(), "fixtures");
        fs::create_dir_all(checkout.fake.path("test/collab/.fake")).unwrap();
        checkout
            .fake
            .answer("go-test--list", "TestOne\nTestTwo\nok\n");
        checkout.fake.answer("go-list", "example/heavy\n");
        checkout
    }

    fn collab_calls(checkout: &Checkout) -> String {
        fs::read_to_string(checkout.fake.path("test/collab/.fake/calls")).unwrap_or_default()
    }

    fn calls_with(fake: &Fake, needle: &str) -> usize {
        fake.calls()
            .iter()
            .filter(|call| call.contains(needle))
            .count()
    }

    #[test]
    fn every_suite_of_the_javascript_repositories_runs_its_commands() {
        for (repo, name) in [(Repo::Website, "misty-website"), (Repo::Ui, "misty-ui")] {
            let checkout = checkout(name, &[]);
            for suite in repo.expand("all") {
                repo.suite(checkout.root(), suite)
                    .unwrap_or_else(|error| panic!("{name} {suite}: {error:#}"));
            }
            repo.suite(checkout.root(), "staged-secrets").unwrap();
            let error = repo.suite(checkout.root(), "nope").unwrap_err().to_string();
            assert!(error.starts_with("Unknown suite nope;"), "{error}");
            assert!(checkout.fake.called("docker run --rm"), "{name}");
            assert!(
                calls_with(&checkout.fake, "protect --staged") == 1,
                "{name}"
            );
            assert!(calls_with(&checkout.fake, "--log-opts=HEAD") == 1, "{name}");
        }
    }

    #[test]
    fn website_suites_are_its_npm_scripts_build_and_browsers() {
        let checkout = checkout("misty-website", &[]);
        for suite in ["web", "build", "e2e"] {
            Repo::Website.run(checkout.root(), suite).unwrap();
        }
        let calls = checkout.fake.calls();
        for expected in [
            "npm run typecheck",
            "npm run lint",
            "npm run test",
            "npm run build",
            "npm exec -- playwright install chromium firefox",
            "npm run test:e2e",
        ] {
            assert!(calls.iter().any(|call| call == expected), "{expected}");
        }
        checkout.fake.fail("npm-run", 2);
        let error = Repo::Website.suite(checkout.root(), "web").unwrap_err();
        assert_eq!(error.downcast_ref::<Failed>().unwrap().0, 2);
    }

    #[test]
    fn the_website_build_runs_beside_the_ui_only_when_checked_out() {
        let checkout = checkout("misty-ui", &[]);
        website::docs_beside(checkout.root()).unwrap();
        let site = Fake::at(&checkout.sibling("misty-website"));
        site.write("package.json", "{}");
        Repo::Ui.suite(checkout.root(), "docs").unwrap();
        assert_eq!(calls_with(&site, "npm run build"), 1);
        site.fail("npm-run", 1);
        assert!(Repo::Ui.suite(checkout.root(), "docs").is_err());
    }

    #[test]
    fn the_app_suites_run_every_crate() {
        let checkout = checkout("misty", &["desktop/src-tauri/tauri.conf.json"]);
        for suite in ["frontend", "runtime", "scripts", "rust-desktop"] {
            Repo::App.suite(checkout.root(), suite).unwrap();
        }
        let calls = checkout.fake.calls();
        assert!(calls.contains(&"npm run typecheck".to_string()));
        assert!(calls.contains(&"npm test".to_string()));
        assert!(calls.contains(&"npm run test:scripts".to_string()));
        assert!(calls.contains(&"npm run typecheck:runtime".to_string()));
        assert!(calls.contains(&"npm run test:runtime".to_string()));
        assert!(calls.contains(
            &"cargo test --locked --quiet --tests --manifest-path desktop/src-tauri/Cargo.toml --workspace"
                .to_string()
        ));
        assert_eq!(calls_with(&checkout.fake, "cargo test"), 1);

        checkout.fake.fail("npm-run", 4);
        let error = Repo::App.suite(checkout.root(), "frontend").unwrap_err();
        assert_eq!(error.downcast_ref::<Failed>().unwrap().0, 4);
        Repo::App.suite(checkout.root(), "secrets").unwrap();
        Repo::App.suite(checkout.root(), "staged-secrets").unwrap();
        assert!(checkout.fake.called("docker run --rm"));
        assert!(checkout
            .fake
            .calls()
            .iter()
            .any(|call| call.contains("--config=/repo/.config/gitleaks.toml")));
        assert!(Repo::App.suite(checkout.root(), "nope").is_err());
    }

    #[test]
    fn the_cloud_go_suite_vets_tests_and_builds_the_dashboard() {
        let checkout = checkout("misty-cloud", &["go.mod"]);
        Repo::Cloud.suite(checkout.root(), "go").unwrap();
        let calls = checkout.fake.calls();
        assert!(calls.contains(&"go vet ./...".to_string()));
        assert!(calls.contains(&"go test -race -count=1 ./...".to_string()));
        assert!(calls
            .iter()
            .any(|call| call.starts_with("go build -o ") && call.ends_with("./cmd/misty-metrics")));
        Repo::Cloud.suite(checkout.root(), "secrets").unwrap();
        Repo::Cloud
            .suite(checkout.root(), "staged-secrets")
            .unwrap();
        assert!(Repo::Cloud.suite(checkout.root(), "nope").is_err());
        checkout.fake.fail("go-vet", 1);
        assert!(Repo::Cloud.suite(checkout.root(), "go").is_err());
    }

    #[test]
    fn a_cloud_commit_runs_the_go_suite_only_when_go_files_change() {
        let checkout = checkout("misty-cloud", &["go.mod"]);
        checkout.stage("README.md", "changed\n");
        cloud::pre_commit(checkout.root()).unwrap();
        assert!(!checkout.fake.called("go vet"));
        checkout.stage("internal/metrics/server.go", "package metrics\n");
        cloud::pre_commit(checkout.root()).unwrap();
        assert!(checkout.fake.called("go vet"));
    }

    #[test]
    fn the_server_suites_size_go_files_migrate_and_shard_the_tests() {
        let checkout = server_checkout();
        keeping_env(SERVER_TEST_ENV, || {
            Repo::Server.suite(checkout.root(), "go").unwrap();
            assert_eq!(std::env::var("DB_NAME").unwrap(), "misty_test");
        });
        Repo::Server
            .suite(checkout.root(), "collab-runtime")
            .unwrap();
        fs::create_dir_all(checkout.fake.path("test/collab/node_modules")).unwrap();
        Repo::Server
            .suite(checkout.root(), "collab-runtime")
            .unwrap();
        Repo::Server.suite(checkout.root(), "secrets").unwrap();
        Repo::Server
            .suite(checkout.root(), "staged-secrets")
            .unwrap();
        assert!(Repo::Server.suite(checkout.root(), "nope").is_err());
        let calls = checkout.fake.calls();
        assert!(calls
            .iter()
            .any(|call| call.starts_with("go run ./cmd/misty-dev-setup")));
        assert!(calls
            .iter()
            .any(|call| call.contains("./test/contract/postgres -run ^(TestOne)$")));
        assert!(calls
            .iter()
            .any(|call| call.contains("./test/contract/postgres -run ^(TestTwo)$")));
        assert!(calls
            .iter()
            .any(|call| call.contains("--config=/repo/.gitleaks.toml")));

        keeping_env(SERVER_TEST_ENV, || {
            checkout.fake.fail("go-test", 1);
            assert!(Repo::Server.suite(checkout.root(), "go").is_err());
            let error = run_isolated_server_tests(checkout.root(), &["./x".into()]).unwrap_err();
            assert_eq!(error.downcast_ref::<Failed>().unwrap().0, 1);
        });
        fs::remove_file(checkout.fake.path(".fake/go-test.exit")).unwrap();
        keeping_env(SERVER_TEST_ENV, || {
            run_server_go_tests(checkout.root(), &["./x".into()]).unwrap();
        });
        fs::remove_file(checkout.fake.path(".misty/bin/goose")).unwrap();
        keeping_env(SERVER_TEST_ENV, || {
            assert!(Repo::Server.suite(checkout.root(), "go").is_err());
        });
        assert!(checkout.fake.called("go install -tags="));
    }

    #[test]
    fn pre_commit_runs_only_the_suites_the_staged_paths_touch() {
        for (repo, name, relevant, expected) in [
            (
                Repo::Website,
                "misty-website",
                "src/a.ts",
                "npm run typecheck",
            ),
            (Repo::Ui, "misty-ui", "desktop/src/a.tsx", "npm test"),
            (Repo::Cloud, "misty-cloud", "internal/a.go", "go vet ./..."),
        ] {
            let checkout = checkout(name, &[]);
            checkout.stage("README.md", "changed\n");
            pre_commit(repo, checkout.root()).unwrap();
            assert!(!checkout.fake.called(expected), "{name}");
            assert!(checkout.fake.called("docker run --rm"), "{name}");
            checkout.stage(relevant, "x\n");
            pre_commit(repo, checkout.root()).unwrap();
            assert!(
                checkout.fake.called(expected),
                "{name}: {:?}",
                checkout.fake.calls()
            );
        }
    }

    fn pre_commit(repo: Repo, root: &Path) -> Result<()> {
        match repo {
            Repo::App => app::pre_commit(root),
            Repo::Server => server::pre_commit(root),
            Repo::Cloud => cloud::pre_commit(root),
            Repo::Website => website::pre_commit(root),
            Repo::Ui => ui::pre_commit(root),
        }
    }

    #[test]
    fn the_app_and_server_pre_commits_need_the_staged_snapshot() {
        let app_checkout = checkout("misty", &["desktop/src-tauri/tauri.conf.json"]);
        app_checkout.stage("README.md", "changed\n");
        app::pre_commit(app_checkout.root()).unwrap();
        assert!(!app_checkout.fake.called("npm"));
        app_checkout.fake.write("untracked.txt", "x");
        assert!(app::pre_commit(app_checkout.root()).is_err());

        let server = server_checkout();
        server.stage("internal/collab/rooms.go", "package collab\n");
        keeping_env(SERVER_TEST_ENV, || {
            server::pre_commit(server.root()).unwrap();
        });
        let calls = server.fake.calls();
        assert!(calls.iter().any(|call| call.contains("protect --staged")));
        assert!(collab_calls(&server).contains("npm test"));
        assert!(calls
            .iter()
            .any(|call| call.starts_with("go list -tags misty_fast_tests -f")));
    }

    #[test]
    fn pre_push_runs_every_suite_on_a_clean_tree() {
        for (repo, name, expected) in [
            (Repo::Website, "misty-website", "npm run test:e2e"),
            (Repo::Ui, "misty-ui", "npm test"),
            (Repo::Cloud, "misty-cloud", "go build"),
        ] {
            let checkout = checkout(name, &[]);
            let push = |root: &Path| match repo {
                Repo::Website => website::pre_push(root),
                Repo::Ui => ui::pre_push(root),
                Repo::Cloud => cloud::pre_push(root),
                _ => unreachable!(),
            };
            push(checkout.root()).unwrap();
            assert!(checkout.fake.called(expected), "{name}");
            fs::write(checkout.fake.path("README.md"), "dirty\n").unwrap();
            let error = push(checkout.root()).unwrap_err().to_string();
            assert!(error.contains("Commit or discard local changes"), "{name}");
        }
    }

    #[test]
    fn server_and_app_pushes_check_public_history_first() {
        let server = server_checkout();
        let head = server.fake.git(&["rev-parse", "HEAD"]).trim().to_string();
        let zero = "0".repeat(40);
        let refs = format!("refs/heads/main {head} refs/heads/main {zero}\n");
        keeping_env(SERVER_TEST_ENV, || {
            server::pre_push(server.root(), &refs).unwrap();
        });
        assert!(collab_calls(&server).contains("npm test"));
        server.fake.write(
            "scripts/check_public_history.py",
            "import sys\nsys.exit(3)\n",
        );
        commit_all(server.root(), "refuse");
        let head = server.fake.git(&["rev-parse", "HEAD"]).trim().to_string();
        let refs = format!("refs/heads/main {head} refs/heads/main {zero}\n");
        assert!(server::pre_push(server.root(), &refs).is_err());

        let app_checkout = checkout("misty", &[".githooks/check_public_history.py"]);
        app_checkout.fake.write(
            ".githooks/check_public_history.py",
            "import sys\nsys.exit(0 if len(sys.argv) == 2 else 1)\n",
        );
        commit_all(app_checkout.root(), "script");
        let head = app_checkout
            .fake
            .git(&["rev-parse", "HEAD"])
            .trim()
            .to_string();
        app::pre_push(
            app_checkout.root(),
            &format!("short\n(delete) {zero} refs/heads/a {head}\nrefs/heads/main {head} refs/heads/main {zero}\n"),
        )
        .unwrap();
    }

    #[test]
    fn pushed_suites_follow_the_pushed_range() {
        let server = server_checkout();
        let first = server.fake.git(&["rev-parse", "HEAD"]).trim().to_string();
        server.fake.write("internal/x.go", "package x\n");
        commit_all(server.root(), "go");
        let second = server.fake.git(&["rev-parse", "HEAD"]).trim().to_string();
        let refs = format!("refs/heads/main {second} refs/heads/main {first}\n");
        assert_eq!(
            server::pushed_suites(server.root(), &refs),
            ["secrets", "go"]
        );
        server.fake.write("docs.md", "x\n");
        commit_all(server.root(), "docs");
        let third = server.fake.git(&["rev-parse", "HEAD"]).trim().to_string();
        let refs = format!("refs/heads/main {third} refs/heads/main {second}\n");
        assert_eq!(server::pushed_suites(server.root(), &refs), ["secrets"]);
        let unknown = "1".repeat(40);
        let refs = format!("refs/heads/main {third} refs/heads/main {unknown}\n");
        assert_eq!(server::pushed_suites(server.root(), &refs), server::ALL);
        assert_eq!(
            server::pushed_suites(server.root(), "nonsense\n"),
            ["secrets"]
        );
    }

    #[test]
    fn secrets_scan_only_what_is_new_since_the_upstream() {
        let checkout = checkout("misty-website", &[]);
        let remote = checkout.sibling("remote.git");
        git_in(
            checkout.root().parent().unwrap(),
            &["init", "-q", "--bare", remote.to_str().unwrap()],
        );
        checkout
            .fake
            .git(&["remote", "add", "origin", remote.to_str().unwrap()]);
        checkout.fake.git(&["push", "-q", "-u", "origin", "main"]);
        Repo::Website.suite(checkout.root(), "secrets").unwrap();
        assert!(!checkout.fake.called("docker"));
        checkout.fake.write("new.txt", "x\n");
        commit_all(checkout.root(), "new");
        Repo::Website.suite(checkout.root(), "secrets").unwrap();
        assert!(checkout
            .fake
            .calls()
            .iter()
            .any(|call| call.contains("--log-opts=origin/main..HEAD")));

        let server = server_checkout();
        let server_remote = server.sibling("server.git");
        git_in(
            server.root().parent().unwrap(),
            &["init", "-q", "--bare", server_remote.to_str().unwrap()],
        );
        server
            .fake
            .git(&["remote", "add", "origin", server_remote.to_str().unwrap()]);
        server.fake.git(&["push", "-q", "origin", "main"]);
        Repo::Server.suite(server.root(), "secrets").unwrap();
        assert!(!server.fake.called("docker"));
    }

    #[test]
    fn a_linked_worktree_mounts_its_own_folder_and_the_shared_git_folder() {
        let checkout = checkout("misty-website", &[]);
        let linked = checkout.sibling("linked");
        checkout.fake.git(&[
            "worktree",
            "add",
            "-q",
            "-b",
            "linked",
            linked.to_str().unwrap(),
        ]);
        let fake = Fake::at(&linked);
        fake.write("new.txt", "x\n");
        commit_all(&linked, "linked");
        Repo::Website.suite(&linked, "secrets").unwrap();
        let call = fake
            .calls()
            .into_iter()
            .find(|call| call.starts_with("docker run"))
            .unwrap();
        let linked_text = linked.display().to_string();
        assert!(call.contains(&format!("-v {linked_text}:{linked_text}:ro")));
        assert!(call.contains(&format!("-w {linked_text}")));
        assert!(call.contains(".git:"));
    }

    #[test]
    fn remembered_passes_skip_a_suite_on_the_same_tree() {
        let checkout = checkout("misty-website", &[]);
        let unique = format!("remembered-{}", std::process::id());
        remember_passes(checkout.root(), false);
        let mut runs = 0;
        runner::run(&unique, || {
            runs += 1;
            Ok(())
        })
        .unwrap();
        runner::run(&unique, || {
            runs += 1;
            Ok(())
        })
        .unwrap();
        runner::remember_passes(PathBuf::from("/dev/null/misty"), String::new());
        assert_eq!(runs, 1);
        let folder = checkout.fake.path(".git/misty/passed");
        let tree = checkout
            .fake
            .git(&["rev-parse", "HEAD^{tree}"])
            .trim()
            .to_string();
        assert_eq!(fs::read_to_string(folder.join(&unique)).unwrap(), tree);

        assert_eq!(tested_tree(checkout.root(), true).unwrap(), tree);
        checkout.stage("README.md", "staged\n");
        assert!(tested_tree(checkout.root(), false).is_none());
        assert_ne!(tested_tree(checkout.root(), true).unwrap(), tree);
        fs::write(checkout.fake.path("README.md"), "unstaged\n").unwrap();
        assert!(tested_tree(checkout.root(), true).is_none());
        remember_passes(checkout.root(), true);
    }

    #[test]
    fn in_turn_streams_each_step_and_stops_at_the_first_failure() {
        let directory = tempfile::tempdir().unwrap();
        let ok = CommandSpec::new("sh").args(["-c", "echo out; echo err >&2"]);
        runner::in_turn(
            directory.path(),
            vec![runner::Step::new("one", [ok.clone(), ok.clone()])],
        )
        .unwrap();
        let error = runner::in_turn(
            directory.path(),
            vec![
                runner::Step::new("two", [CommandSpec::new("sh").args(["-c", "exit 5"])]),
                runner::Step::new("never", [ok]),
            ],
        )
        .unwrap_err();
        assert_eq!(error.downcast_ref::<Failed>().unwrap().0, 5);
        let error = runner::in_turn(
            directory.path(),
            vec![runner::Step::new(
                "missing",
                [CommandSpec::new("misty-no-such-program")],
            )],
        )
        .unwrap_err();
        assert_eq!(error.downcast_ref::<Failed>().unwrap().0, 127);
        assert_eq!(error.to_string(), "a check failed (exit code 127)");
        runner::sequence(directory.path(), 0, &[]).unwrap();
        assert!(runner::run("failing", || bail!("broken")).is_err());
    }

    #[test]
    fn hook_jobs_come_from_the_environment_and_reach_every_tool() {
        let directory = tempfile::tempdir().unwrap();
        keeping_env(&["MISTY_HOOK_JOBS"], || {
            std::env::remove_var("MISTY_HOOK_JOBS");
            assert_eq!(runner::jobs(), "4");
            std::env::set_var("MISTY_HOOK_JOBS", "0");
            assert_eq!(runner::jobs(), "4");
            std::env::set_var("MISTY_HOOK_JOBS", " 2 ");
            assert_eq!(runner::jobs(), "2");
            let check = runner::light(CommandSpec::new("sh").args([
                "-c",
                "test \"$CARGO_BUILD_JOBS$RUST_TEST_THREADS$GOMAXPROCS\" = 222",
            ]));
            assert_eq!(check.exit_code(directory.path()).unwrap(), 0);
        });
    }

    #[test]
    fn commit_message_files_are_read_and_explained() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("COMMIT_EDITMSG");
        fs::write(&file, "fix(cli): read the file\n").unwrap();
        commit_message::check_file(&file).unwrap();
        fs::write(&file, "# nothing\n\n").unwrap();
        assert!(commit_message::check_file(&file)
            .unwrap_err()
            .to_string()
            .contains("empty"));
        fs::write(&file, "Fixed things\n").unwrap();
        let error = commit_message::check_file(&file).unwrap_err().to_string();
        assert!(error.contains("Conventional Commits"));
        assert!(error.contains("feat, fix"));
        assert!(commit_message::check_file(&directory.path().join("missing")).is_err());
        assert_eq!(
            commit_message::subject_of("# ------------------------ >8\nfix(a): b\n"),
            None
        );
        for (subject, problem) in [
            ("feat(ui grouped rows: x", "closing parenthesis"),
            ("feat ui: x", "scope in parentheses"),
            ("wip(ui): x", "isn't one of the types"),
            ("feat(ui):  x", "needs a description"),
        ] {
            assert!(
                commit_message::check(subject)
                    .unwrap_err()
                    .contains(problem),
                "{subject}"
            );
        }
    }

    #[test]
    fn install_writes_hooks_into_every_checkout_beside_misty() {
        let base = tempfile::tempdir().unwrap();
        let base = base.path().canonicalize().unwrap();
        let workspace = crate::workspace::Workspace::from_root(base.clone()).unwrap();
        assert!(install(&workspace)
            .unwrap_err()
            .to_string()
            .contains("No checkouts found"));
        for name in ["misty", "misty-server", "other"] {
            let root = base.join(name);
            fs::create_dir_all(&root).unwrap();
            init_repo(&root);
        }
        fs::create_dir_all(base.join("not-a-checkout")).unwrap();
        install(&workspace).unwrap();
        for name in ["misty", "misty-server"] {
            for hook in ["pre-commit", "pre-push", "commit-msg"] {
                let script =
                    fs::read_to_string(base.join(name).join(".git/hooks").join(hook)).unwrap();
                assert!(script.contains(&format!("hook {hook}")), "{name} {hook}");
            }
        }
        assert!(base.join("other/.git/hooks/commit-msg").is_file());
        assert!(!base.join("other/.git/hooks/pre-commit").exists());
        assert!(
            git_in(&base.join("misty"), &["config", "--local", "--list"])
                .lines()
                .all(|line| !line.starts_with("core.hookspath"))
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(base.join("misty/.git/hooks/pre-push"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
    }

    #[test]
    fn toplevel_and_staged_paths_read_git() {
        let checkout = checkout("misty-website", &[]);
        let nested = checkout.fake.path("content/deep");
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(toplevel(&nested).unwrap(), checkout.root());
        assert!(toplevel(Path::new("/")).is_err());
        checkout.stage("content/a.md", "x\n");
        fs::remove_file(checkout.fake.path("README.md")).unwrap();
        checkout.fake.git(&["add", "-A"]);
        let staged = staged_paths(checkout.root()).unwrap();
        assert_eq!(
            staged.lines().collect::<Vec<_>>(),
            ["README.md", "content/a.md"]
        );
        assert!(require_clean_tree(checkout.root(), false).is_err());
        commit_all(checkout.root(), "more");
        require_clean_tree(checkout.root(), true).unwrap();
        checkout.fake.write("stray.txt", "x");
        require_clean_tree(checkout.root(), false).unwrap();
        assert!(require_clean_tree(checkout.root(), true).is_err());
    }
}

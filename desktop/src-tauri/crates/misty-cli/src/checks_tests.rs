use std::{fs, path::Path};

use crate::{
    checks,
    test_support::{keeping_env, Fake, SERVER_TEST_ENV},
    workspace::Workspace,
};

struct Org {
    _base: tempfile::TempDir,
    workspace: Workspace,
    misty: Fake,
    cli: Fake,
    server: Fake,
    website: Fake,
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
    let server = Fake::at(&root.join("misty-server"));
    server.write("go.mod", "module example\n");
    fs::create_dir_all(server.path("test/collab/.fake")).unwrap();
    server.write(".misty/bin/goose", "#!/bin/sh\nexit 0\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            server.path(".misty/bin/goose"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    server.answer("gofmt", "");
    server.answer("go-test--list", "TestOne\n");
    server.answer("go-list", "example/heavy\n");
    let website = Fake::at(&root.join("misty-website"));
    website.write("package.json", "{}");
    let workspace = Workspace::from_root(root.join("misty")).unwrap();
    assert_eq!(workspace.server, server.root);
    Org {
        _base: base,
        workspace,
        misty,
        cli,
        server,
        website,
    }
}

fn has(fake: &Fake, call: &str) -> bool {
    fake.calls().iter().any(|line| line == call)
}

#[test]
fn the_cli_check_is_fmt_clippy_and_test() {
    let org = org();
    checks::cli(&org.workspace).unwrap();
    assert_eq!(
        org.cli.calls(),
        [
            "cargo fmt --all -- --check",
            "cargo clippy --all-targets -- -D warnings",
            "cargo test --all-targets --locked",
        ]
    );
    org.cli.fail("cargo-clippy", 1);
    assert!(checks::cli(&org.workspace).is_err());
    assert_eq!(org.cli.calls().len(), 5);
}

#[test]
fn the_app_check_runs_npm_formatting_clippy_and_the_hook_suites() {
    let org = org();
    checks::app(&org.workspace).unwrap();
    for call in [
        "npm run check",
        "cargo fmt --manifest-path desktop/src-tauri/Cargo.toml --all -- --check",
        "cargo clippy --manifest-path desktop/src-tauri/Cargo.toml --all-targets",
    ] {
        assert!(has(&org.misty, call), "{call}");
    }
    assert!(has(&org.misty, "npm run typecheck --prefix mobile"));
    assert!(has(&org.misty, "npm test --prefix mobile"));
    fs::remove_file(org.cli.path("Cargo.toml")).unwrap();
    assert!(checks::app(&org.workspace)
        .unwrap_err()
        .to_string()
        .contains("The misty command was not found"));
}

#[test]
fn the_release_check_scans_secrets() {
    let org = org();
    checks::release(&org.workspace).unwrap();
    for call in [
        "npm run check:format",
        "npm run check:size",
        "npm run audit:production",
        "cargo clippy --manifest-path desktop/src-tauri/Cargo.toml --all-targets",
    ] {
        assert!(has(&org.misty, call), "{call}");
    }
}

#[test]
fn the_release_check_runs_every_check_and_names_each_failure() {
    let org = org();
    org.misty.fail("npm-run", 1);
    let error = checks::release(&org.workspace).unwrap_err().to_string();
    for name in ["format", "frontend", "scripts", "size", "audit"] {
        assert!(error.contains(name), "{error}");
    }
    assert!(!error.contains("clippy"), "{error}");
    assert!(has(
        &org.misty,
        "cargo clippy --manifest-path desktop/src-tauri/Cargo.toml --all-targets"
    ));
}

#[test]
fn the_server_check_needs_formatted_go_then_runs_its_suites() {
    let org = org();
    keeping_env(SERVER_TEST_ENV, || {
        checks::server(&org.workspace).unwrap();
    });
    assert!(has(&org.server, "gofmt -l ."));
    assert!(has(&org.server, "go vet ./..."));
    assert!(org
        .server
        .calls()
        .iter()
        .any(|call| call.starts_with("go test -race")));
    let collab = fs::read_to_string(org.server.path("test/collab/.fake/calls")).unwrap();
    assert!(collab.contains("npm test"));
    org.server.answer("gofmt", "internal/a.go\n");
    let error = checks::server(&org.workspace).unwrap_err().to_string();
    assert!(error.contains("Go formatting is required:\ninternal/a.go"));
    fs::remove_file(org.server.path("go.mod")).unwrap();
    assert!(checks::server(&org.workspace).is_err());
}

#[test]
fn the_website_check_builds_and_runs_its_browsers() {
    let org = org();
    checks::website(&org.workspace).unwrap();
    for script in ["typecheck", "lint", "test", "build", "test:e2e"] {
        assert!(has(&org.website, &format!("npm run {script}")), "{script}");
    }
}

#[test]
fn features_run_vitest_in_the_app() {
    let org = org();
    checks::features(&org.workspace).unwrap();
    assert_eq!(org.misty.calls(), ["npm test -- desktop/src/features"]);
    fs::remove_dir_all(org.misty.path("desktop/src/features")).unwrap();
    assert!(checks::features(&org.workspace)
        .unwrap_err()
        .to_string()
        .contains("features directory is missing"));
}

#[test]
fn all_checks_every_checkout() {
    let org = org();
    keeping_env(SERVER_TEST_ENV, || {
        checks::all(&org.workspace).unwrap();
    });
    assert!(has(&org.misty, "npm run check"));
    assert!(has(&org.server, "go vet ./..."));
    assert!(has(&org.website, "npm run test:e2e"));
    assert!(has(&org.website, "npm run build"));
    assert!(has(&org.cli, "cargo test --all-targets --locked"));
}

#[test]
fn coverage_collects_every_report_it_can_make() {
    let org = org();
    org.server.answer(
        "go-tool-cover",
        "a.go:1 f 50.0%\ntotal: (statements) 61.2%\n",
    );
    keeping_env(SERVER_TEST_ENV, || {
        checks::coverage(&org.workspace).unwrap();
    });
    assert!(has(&org.misty, "npm run test:coverage"));
    assert!(has(&org.website, "npm run test:coverage"));
    assert!(has(
        &org.misty,
        "cargo llvm-cov --locked --workspace --no-fail-fast --ignore-filename-regex /vendor/ --manifest-path desktop/src-tauri/Cargo.toml --html --output-dir coverage/rust"
    ));
    assert!(has(
        &org.server,
        "go tool cover -html=coverage/go.out -o coverage/index.html"
    ));
    assert!(org
        .server
        .calls()
        .iter()
        .any(|call| call.contains("-coverprofile=coverage/go.out -coverpkg=./internal/... ./...")));
    assert!(org.server.path("coverage").is_dir());

    let before = org.misty.calls().len();
    org.misty.fail("cargo-llvm-cov", 1);
    fs::remove_file(org.server.path("go.mod")).unwrap();
    checks::coverage(&org.workspace).unwrap();
    let calls = org.misty.calls();
    assert_eq!(calls.len(), before + 2);
    assert_eq!(calls.last().unwrap(), "cargo llvm-cov --version");
}

#[test]
fn go_sizes_pass_small_files_and_fail_huge_ones() {
    let directory = tempfile::tempdir().unwrap();
    let write = |name: &str, lines: usize| {
        fs::write(directory.path().join(name), "x\n".repeat(lines)).unwrap();
    };
    write("small.go", 10);
    checks::go_file_sizes(directory.path()).unwrap();
    write("medium.go", 320);
    checks::go_file_sizes(directory.path()).unwrap();
    write("large.go", 501);
    let error = checks::go_file_sizes(directory.path())
        .unwrap_err()
        .to_string();
    assert_eq!(error, "Go files exceed 500 lines");
    assert!(checks::go_file_sizes(Path::new("/nonexistent/misty-server")).is_ok());
}

use std::{
    collections::BTreeSet,
    path::Path,
    process::{Output, Stdio},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use anyhow::{Context, Result};

use super::{
    postgres::{Disposable, Options},
    runner::Failed,
};
use crate::process::CommandSpec;

const PASSWORD: &str = "misty-test-password";
const GOOSE_TAGS: &str = "no_clickhouse no_libsql no_mssql no_mysql no_sqlite3 no_vertica no_ydb";
const HEAVY: &str = "./test/contract/postgres";

const FOUNDATIONS: &[&str] = &[
    "go.mod",
    "go.sum",
    "internal/platform/db/migrations/",
    "test/testkit/",
    "scripts/",
    "cmd/misty-dev-setup/",
    ".misty/",
];

/// The packages a change can break: those holding a changed Go file, every package that depends on
/// one of them, and every package whose tests import one. None when the change touches something
/// every test stands on (the module, migrations, the test kit), so everything runs.
pub fn affected<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<Option<Vec<String>>> {
    let mut folders = BTreeSet::new();
    for path in paths {
        if FOUNDATIONS
            .iter()
            .any(|foundation| path == *foundation || path.starts_with(foundation))
        {
            return Ok(None);
        }
        if path.ends_with(".go") {
            let folder = Path::new(path)
                .parent()
                .map(|parent| parent.to_string_lossy().into_owned())
                .unwrap_or_default();
            folders.insert(folder);
        }
    }
    if folders.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let go = |arguments: &[&str]| CommandSpec::new("go").args(arguments).capture(root);
    let module = go(&["list", "-m"])?.trim().to_string();
    let changed: BTreeSet<String> = folders
        .into_iter()
        .map(|folder| {
            if folder.is_empty() {
                module.clone()
            } else {
                format!("{module}/{folder}")
            }
        })
        .collect();
    let listing = go(&[
        "list",
        "-tags",
        "misty_fast_tests",
        "-f",
        "{{.ImportPath}}\t{{join .Deps \" \"}}\t{{join .TestImports \" \"}} {{join .XTestImports \" \"}}",
        "./...",
    ])?;
    let rows: Vec<(String, Vec<String>, Vec<String>)> = listing
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let package = fields.next()?.to_string();
            let words = |field: Option<&str>| {
                field
                    .unwrap_or_default()
                    .split_whitespace()
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            };
            Some((package, words(fields.next()), words(fields.next())))
        })
        .collect();
    let touched: BTreeSet<&String> = rows
        .iter()
        .filter(|(package, deps, _)| {
            changed.contains(package) || deps.iter().any(|dep| changed.contains(dep))
        })
        .map(|(package, _, _)| package)
        .collect();
    Ok(Some(
        rows.iter()
            .filter(|(package, _, tests)| {
                touched.contains(package) || tests.iter().any(|test| touched.contains(test))
            })
            .map(|(package, _, _)| package.clone())
            .collect(),
    ))
}

pub fn run(root: &Path, arguments: &[String]) -> Result<()> {
    run_within(root, arguments, None)
}

/// Before a server commit goes to production: every test, race detector on, on that exact commit,
/// checked out apart from the working tree.
pub fn verify_commit(server: &Path, commit: &str) -> Result<()> {
    let folder = tempfile::Builder::new()
        .prefix("misty-server-verify-")
        .tempdir()?;
    let checkout = folder.path().join("misty-server");
    CommandSpec::new("git")
        .args(["worktree", "add", "--detach"])
        .arg(checkout.as_os_str())
        .arg(commit)
        .capture(server)
        .context("could not check out that misty-server commit")?;
    println!(
        "Running every misty-server test on {} before pinning it.",
        &commit[..commit.len().min(8)]
    );
    let result = run(&checkout, &[]);
    let _ = CommandSpec::new("git")
        .args(["worktree", "remove", "--force"])
        .arg(checkout.as_os_str())
        .capture(server);
    result.context("misty-server's tests failed on that commit, so it was not pinned")
}

pub fn run_only(root: &Path, packages: &[String]) -> Result<()> {
    if packages.is_empty() {
        println!("No Go package is affected by this change.");
        return Ok(());
    }
    println!(
        "Testing the {} Go packages this change affects.",
        packages.len()
    );
    run_within(root, &[], Some(packages))
}

fn run_within(root: &Path, arguments: &[String], only: Option<&[String]>) -> Result<()> {
    let database = Disposable::start(Options {
        label: "server-tests",
        user: "misty",
        password: PASSWORD,
        database: "misty_test",
        memory: "2g",
        settings: &[
            "checkpoint_timeout=30s",
            "fsync=off",
            "synchronous_commit=off",
            "full_page_writes=off",
        ],
    })?;
    let port = database.port.to_string();
    for (name, value) in [
        ("DB_HOST", "127.0.0.1"),
        ("DB_PORT", port.as_str()),
        ("DB_USER", "misty"),
        ("DB_PASSWORD", PASSWORD),
        ("DB_NAME", "misty_test"),
        ("DB_SSLMODE", "disable"),
        ("TEST_DB_HOST", "127.0.0.1"),
        ("TEST_DB_PORT", port.as_str()),
        ("TEST_DB_USER", "misty"),
        ("TEST_DB_PASSWORD", PASSWORD),
        ("TEST_DB_NAME", "misty_test"),
        ("TEST_DB_SSLMODE", "disable"),
        ("MISTY_ENVIRONMENT", ""),
    ] {
        std::env::set_var(name, value);
    }
    migrate(root, &port)?;

    if !arguments.is_empty() {
        let output = go_test(root, "misty_test", arguments)?;
        print_quietly(&output);
        return finish(output.status.code());
    }

    // Few at a time, so a commit leaves the computer usable. The later parts reuse what the first ones built.
    let at_once = count("MISTY_SERVER_HOOK_JOBS", 3);
    let heavy_shards = count("MISTY_GO_HEAVY_SHARDS", 5);
    let other_jobs = count("MISTY_GO_OTHER_JOBS", 5);
    let go = |arguments: &[&str]| CommandSpec::new("go").args(arguments).capture(root);
    let heavy_package = go(&["list", HEAVY])?.trim().to_string();
    let wanted: Vec<String> = match only {
        Some(packages) => packages.to_vec(),
        None => go(&["list", "./..."])?
            .lines()
            .map(str::to_string)
            .collect(),
    };
    let heavy_tests: Vec<String> = if wanted.contains(&heavy_package) {
        go(&["test", "-list", "^Test", "-tags", "misty_fast_tests", HEAVY])?
            .lines()
            .filter(|line| line.starts_with("Test"))
            .map(str::to_string)
            .collect()
    } else {
        Vec::new()
    };
    let others: Vec<String> = wanted
        .into_iter()
        .filter(|package| *package != heavy_package)
        .collect();

    let mut jobs: Vec<(String, Vec<String>)> = Vec::new();
    for shard in 0..heavy_shards {
        let names: Vec<&str> = heavy_tests
            .iter()
            .skip(shard)
            .step_by(heavy_shards)
            .map(String::as_str)
            .collect();
        if !names.is_empty() {
            jobs.push((
                format!("misty_test_{}", shard + 1),
                vec![
                    HEAVY.into(),
                    "-run".into(),
                    format!("^({})$", names.join("|")),
                ],
            ));
        }
    }
    for slot in 0..other_jobs {
        let packages: Vec<String> = others
            .iter()
            .skip(slot)
            .step_by(other_jobs)
            .cloned()
            .collect();
        if !packages.is_empty() {
            jobs.push((format!("misty_test_{}", heavy_shards + slot + 1), packages));
        }
    }
    for (name, _) in &jobs {
        database.exec(&[
            "psql",
            "-q",
            "-U",
            "misty",
            "-d",
            "postgres",
            "-v",
            "ON_ERROR_STOP=1",
            "-c",
            &format!("CREATE DATABASE {name} TEMPLATE misty_test"),
        ])?;
    }
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..at_once.min(jobs.len()) {
            scope.spawn(|| {
                while let Some((name, arguments)) = jobs.get(next.fetch_add(1, Ordering::SeqCst)) {
                    let passed = match go_test(root, name, arguments) {
                        Ok(output) => {
                            print_quietly(&output);
                            output.status.success()
                        }
                        Err(error) => {
                            eprintln!("{error:#}");
                            false
                        }
                    };
                    if !passed {
                        failed.store(true, Ordering::SeqCst);
                    }
                }
            });
        }
    });
    let failed = failed.into_inner();
    drop(database);
    finish(Some(if failed { 1 } else { 0 }))
}

fn migrate(root: &Path, port: &str) -> Result<()> {
    let bin = root.join(".misty/bin");
    let goose = bin.join("goose");
    if !goose.is_file() {
        CommandSpec::new("go")
            .arg("install")
            .arg(format!("-tags={GOOSE_TAGS}"))
            .arg("github.com/pressly/goose/v3/cmd/goose@v3.27.3")
            .env("GOBIN", bin.as_os_str())
            .run(root)?;
    }
    let dsn = format!(
        "host=127.0.0.1 port={port} user=misty password={PASSWORD} dbname=misty_test sslmode=disable"
    );
    CommandSpec::new(goose.as_os_str())
        .args([
            "-dir",
            "internal/platform/db/migrations",
            "postgres",
            dsn.as_str(),
            "up",
        ])
        .capture(root)
        .context("could not apply the migrations")?;
    CommandSpec::new("go")
        .args(["run", "./cmd/misty-dev-setup", "grant-app-role"])
        .env("PGHOST", "127.0.0.1")
        .env("PGPORT", port)
        .env("PGUSER", "misty")
        .env("PGPASSWORD", PASSWORD)
        .env("PGDATABASE", "misty_test")
        .env("DB_NAME", "misty_test")
        .env("DB_MIGRATION_USER", "misty")
        .env("DB_MIGRATION_PASSWORD", PASSWORD)
        .env("DB_USER", "misty_app")
        .env("DB_PASSWORD", "misty-app-test-password")
        .capture(root)
        .context("could not grant the application role")?;
    Ok(())
}

fn go_test(root: &Path, database: &str, arguments: &[String]) -> Result<Output> {
    CommandSpec::new("go")
        .env("GOMAXPROCS", "2")
        .args([
            "test",
            "-race",
            "-tags",
            "misty_fast_tests",
            "-p",
            "1",
            "-timeout",
            "30m",
            "-count=1",
        ])
        .args(arguments)
        .env("DB_NAME", database)
        .env("TEST_DB_NAME", database)
        .command(root)
        .stdin(Stdio::null())
        .output()
        .context("could not start go test")
}

fn print_quietly(output: &Output) {
    // Keeps the lines of one part together.
    let _whole = std::io::stdout().lock();
    for bytes in [&output.stdout, &output.stderr] {
        for line in String::from_utf8_lossy(bytes).lines() {
            if !line.starts_with("ok ") && !line.contains("no test files") {
                println!("{line}");
            }
        }
    }
}

fn count(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

fn finish(code: Option<i32>) -> Result<()> {
    match code {
        Some(0) => Ok(()),
        code => Err(Failed(code.unwrap_or(1)).into()),
    }
}

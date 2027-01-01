use std::{env, fs};

use anyhow::{bail, Context, Result};

use super::{dev_database, ensure_dev_compose_env, pin_server_version, DEV_DB_HOST};
use crate::{
    process::{command_exists, CommandSpec},
    workspace::Workspace,
};

pub fn test(workspace: &Workspace, arguments: &[String]) -> Result<()> {
    let server = workspace.server.as_path();
    let compose = development_compose();
    let explicit_host = var("TEST_DB_HOST");
    let explicit_user = var("TEST_DB_USER");
    let explicit_sslmode = var("TEST_DB_SSLMODE");

    if let Ok(database) = dev_database(workspace) {
        set_default("TEST_DB_PORT", database.port.to_string());
        set_default("TEST_DB_USER", database.owner);
        set_default("TEST_DB_PASSWORD", database.owner_password);
        set_default("TEST_DB_NAME", format!("{}_test", database.name));
    }
    set_default("TEST_DB_SSLMODE", "disable".into());

    let bootstrap = var("BOOTSTRAP_TEST_DB").unwrap_or_else(|| "auto".into());
    let local = matches!(
        var("TEST_DB_HOST").as_deref(),
        None | Some("localhost" | "127.0.0.1" | "::1")
    );
    if bootstrap == "1"
        || bootstrap == "true"
        || (bootstrap == "auto" && explicit_host.is_none() && local)
    {
        bootstrap_database(
            workspace,
            &compose,
            explicit_user.is_some(),
            explicit_sslmode.is_some(),
        )?;
    }

    let code = CommandSpec::new("go")
        .args(["test", "-p", "1", "./...", "-count=1"])
        .args(arguments)
        .exit_code(server)?;
    if code != 0 {
        return Err(crate::hooks::Failed(code).into());
    }
    Ok(())
}

fn bootstrap_database(
    workspace: &Workspace,
    compose: &CommandSpec,
    explicit_user: bool,
    explicit_sslmode: bool,
) -> Result<()> {
    if !command_exists("docker") {
        bail!("TEST_DB_HOST is not set and Docker is not available.\nSet TEST_DB_* for an existing Postgres instance, then rerun misty dev server test.");
    }
    let server = workspace.server.as_path();
    let database = dev_database(workspace)?;
    let host = var("TEST_DB_HOST").unwrap_or_else(|| DEV_DB_HOST.into());
    let host = if matches!(host.as_str(), "localhost" | "::1") {
        DEV_DB_HOST.into()
    } else {
        host
    };
    env::set_var("TEST_DB_HOST", host);
    env::set_var("TEST_DB_PORT", database.port.to_string());
    if !explicit_user {
        env::set_var("TEST_DB_USER", &database.owner);
        env::set_var("TEST_DB_PASSWORD", &database.owner_password);
    }
    let admin = var("TEST_DB_USER").unwrap_or_default();
    if !explicit_sslmode {
        env::set_var("TEST_DB_SSLMODE", "disable");
    }
    set_default("DB_USER", admin.clone());
    set_default("DB_PASSWORD", var("TEST_DB_PASSWORD").unwrap_or_default());
    set_default("DB_NAME", database.name.clone());
    set_default("DB_PORT", var("TEST_DB_PORT").unwrap_or_default());
    let name = var("TEST_DB_NAME").unwrap_or_default();
    let maintenance = database.name.as_str();
    pin_server_version(workspace)?;
    ensure_dev_compose_env(workspace);

    compose.clone().args(["up", "-d", "postgres"]).run(server)?;
    while !compose
        .clone()
        .args([
            "exec",
            "-T",
            "postgres",
            "pg_isready",
            "-U",
            admin.as_str(),
            "-d",
            maintenance,
        ])
        .succeeds(server)
    {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    if !name.to_lowercase().contains("test") {
        bail!("Refusing to recreate non-test database: {name}");
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("Refusing test database name with unsupported characters: {name}");
    }
    let psql = |database: &str| {
        compose.clone().args([
            "exec",
            "-T",
            "postgres",
            "psql",
            "-v",
            "ON_ERROR_STOP=1",
            "-U",
            admin.as_str(),
            "-d",
            database,
        ])
    };
    psql("postgres").run_with_input(
        server,
        format!(
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '{name}' AND pid <> pg_backend_pid();\nDROP DATABASE IF EXISTS \"{name}\";\nCREATE DATABASE \"{name}\";\n"
        )
        .as_bytes(),
    )?;

    let mut migrations: Vec<_> = fs::read_dir(server.join("internal/platform/db/migrations"))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "sql"))
        .collect();
    migrations.sort();
    let mut versions = String::from(
        "CREATE TABLE IF NOT EXISTS goose_db_version (id SERIAL PRIMARY KEY, version_id BIGINT NOT NULL, is_applied BOOLEAN NOT NULL, tstamp TIMESTAMP NULL DEFAULT now());\nTRUNCATE goose_db_version RESTART IDENTITY;\nINSERT INTO goose_db_version (version_id, is_applied) VALUES (0, true);\n",
    );
    for migration in &migrations {
        let text = fs::read_to_string(migration)
            .with_context(|| format!("could not read {}", migration.display()))?;
        psql(&name)
            .arg("--single-transaction")
            .run_with_input(server, up_section(&text).as_bytes())?;
        let file = migration.file_name().unwrap_or_default().to_string_lossy();
        let version = file.split('_').next().unwrap_or_default();
        versions.push_str(&format!(
            "INSERT INTO goose_db_version (version_id, is_applied) VALUES ({version}, true);\n"
        ));
    }
    psql(&name).run_with_input(server, versions.as_bytes())
}

pub(super) fn up_section(migration: &str) -> String {
    let mut inside = false;
    let mut up = String::new();
    for line in migration.lines() {
        if line == "-- +goose Up" {
            inside = true;
            continue;
        }
        if line == "-- +goose Down" {
            inside = false;
        }
        if inside && !line.starts_with("-- +goose") {
            up.push_str(line);
            up.push('\n');
        }
    }
    up
}

fn development_compose() -> CommandSpec {
    let directory = crate::misty_conf::server_env_dir();
    let mut compose = CommandSpec::new("docker").arg("compose");
    if directory.is_dir() {
        let mut files: Vec<_> = walkdir::WalkDir::new(&directory)
            .into_iter()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().is_file())
            .map(|entry| entry.into_path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "env"))
            .collect();
        files.sort();
        for file in files {
            compose = compose.arg("--env-file").arg(file.as_os_str());
        }
    }
    compose.args(["-f", "compose.dev.yml"])
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

fn set_default(name: &str, value: String) {
    if var(name).is_none() {
        env::set_var(name, value);
    }
}

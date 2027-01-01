use anyhow::{bail, Result};

use super::{dev_database, DEV_DB_HOST};
use crate::{
    process::{command_exists, CommandSpec},
    workspace::Workspace,
};

const MIGRATIONS: &str = "internal/platform/db/migrations";

pub fn goose(workspace: &Workspace, arguments: &[String]) -> Result<()> {
    if arguments.is_empty() {
        bail!("Name a goose command, such as: misty dev server goose status | up | down");
    }
    if !command_exists("goose") {
        bail!("goose is not installed. Install it with:\n  go install github.com/pressly/goose/v3/cmd/goose@latest");
    }
    let database = dev_database(workspace)?;
    let dsn = format!(
        "host={DEV_DB_HOST} port={} user={} password={} dbname={} sslmode=disable",
        database.port, database.owner, database.owner_password, database.name
    );
    let status = CommandSpec::new("goose")
        .args(["-dir", MIGRATIONS, "postgres", dsn.as_str()])
        .args(arguments)
        .command(&workspace.server)
        .status()?;
    let code = status.code().unwrap_or(1);
    if code != 0 {
        return Err(crate::hooks::Failed(code).into());
    }
    Ok(())
}

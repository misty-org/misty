use std::{
    collections::BTreeMap,
    env, fs,
    net::Ipv4Addr,
    thread,
    time::{Duration, Instant},
};

use anyhow::{bail, Context, Result};
use base64::Engine;
use rand::{rngs::OsRng, RngCore};
use serde_json::json;
use url::Url;

use crate::{environment, process::CommandSpec, workspace::Workspace};

mod dev;
pub use dev::*;
mod env_files;
use env_files::*;
mod health;
pub use health::*;
mod tunnel;
pub use tunnel::*;
mod r2;
pub use r2::*;
mod goose;
pub use goose::goose;
pub mod reports;
mod stack_test;
pub use stack_test::stack_test;
mod test_db;
pub use test_db::test;
#[cfg(test)]
mod tests;

pub(crate) const DEV_DB_HOST: &str = "127.0.0.1";

pub(crate) struct DevDatabase {
    pub(crate) port: u16,
    pub(crate) name: String,
    pub(crate) owner: String,
    pub(crate) owner_password: String,
}

pub(crate) fn dev_database(workspace: &Workspace) -> Result<DevDatabase> {
    let secrets = environment::read(workspace)?;
    let password = secrets
        .get("DB_MIGRATION_PASSWORD")
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .with_context(|| {
            format!(
                "DB_MIGRATION_PASSWORD is missing: it goes in {} (misty dev setup server makes it)",
                environment::root(workspace).join("database.env").display()
            )
        })?;
    Ok(DevDatabase {
        port: dev_port(workspace, "DB_PORT")?,
        name: dev_setting(workspace, "DB_NAME")?,
        owner: dev_setting(workspace, "DB_MIGRATION_USER")?,
        owner_password: password,
    })
}

pub(crate) fn dev_setting(workspace: &Workspace, name: &str) -> Result<String> {
    environment::settings(workspace)?
        .get(name)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .with_context(|| format!("{name} is missing: misty dev setup server writes it"))
}

pub(crate) fn dev_port(workspace: &Workspace, name: &str) -> Result<u16> {
    dev_setting(workspace, name)?
        .parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
        .with_context(|| format!("{name} must be a port"))
}

pub(crate) fn development_compose() -> CommandSpec {
    compose("compose.dev.yml")
}

fn compose(file: &str) -> CommandSpec {
    CommandSpec::new("docker")
        .env("COMPOSE_DISABLE_ENV_FILE", "1")
        .env_remove("COMPOSE_ENV_FILES")
        .args(["compose", "--file", file])
}

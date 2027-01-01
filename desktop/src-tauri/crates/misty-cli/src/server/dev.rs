use super::*;

pub fn up(workspace: &Workspace, build: bool, verbose: bool) -> Result<()> {
    initialize_development_secrets(workspace)?;
    pin_server_version(workspace)?;
    environment::check(workspace)?;
    validate_development_secrets(workspace)?;
    if !set_lan_address() {
        eprintln!("No local network address found; calls reach only this computer.");
    }
    ports(workspace)?;
    println!("Starting server containers…");
    let command = development_up_command(build);
    let log = workspace.server.join(".misty/logs/startup.log");
    let result = command.run_logged(&workspace.server, &log, &diagnostic_secrets(workspace)?);
    if verbose && log.exists() {
        eprintln!("{}", fs::read_to_string(&log)?);
    }
    result?;
    let started = Instant::now();
    while health(workspace).is_err() {
        if started.elapsed() > Duration::from_secs(120) {
            status(workspace)?;
            bail!(
                "server was not ready within 120 seconds; run misty dev server logs SERVICE --tail 100"
            );
        }
        thread::sleep(Duration::from_secs(2));
    }
    status(workspace)?;
    println!("API: {}", development_api_url());
    Ok(())
}

pub(super) fn pin_server_version(workspace: &Workspace) -> Result<()> {
    if env::var("MISTY_SERVER_VERSION").is_ok_and(|value| !value.is_empty()) {
        return Ok(());
    }
    let version = CommandSpec::new("git")
        .args(["rev-parse", "HEAD"])
        .capture(&workspace.server)?
        .trim()
        .to_owned();
    if version.is_empty() {
        bail!("misty-server's checkout has no commit to build the development API from");
    }
    env::set_var("MISTY_SERVER_VERSION", version);
    Ok(())
}

pub fn initialize_development_secrets(workspace: &Workspace) -> Result<()> {
    let values = environment::read(workspace)?;
    let present = |name: &str| values.get(name).is_some_and(|value| !value.is_empty());
    for name in DEVELOPMENT_SECRETS {
        if present(name) {
            continue;
        }
        let moved = environment::names_in_files(workspace)?
            .into_iter()
            .find(|(file, key, value)| {
                matches!(file.as_str(), "runtime.env" | "database.env")
                    && key == name
                    && !value.trim().is_empty()
            })
            .map(|(_, _, value)| value.trim().to_owned())
            .or_else(|| {
                (name.starts_with("DB_") && development_volume_exists(workspace))
                    .then(|| OLD_DATABASE_PASSWORD.to_owned())
            });
        let secret = moved.unwrap_or_else(|| {
            let mut bytes = [0_u8; 32];
            OsRng.fill_bytes(&mut bytes);
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
        });
        environment::set(workspace, name, &secret)?;
    }
    Ok(())
}

pub(crate) const OLD_DATABASE_PASSWORD: &str = "misty";

fn development_volume_exists(workspace: &Workspace) -> bool {
    !cfg!(test)
        && CommandSpec::new("docker")
            .args(["volume", "inspect", "misty-server_pgdata"])
            .succeeds(&workspace.server)
}

pub fn old_database_password(workspace: &Workspace) -> Option<String> {
    let values = environment::read(workspace).ok()?;
    ["DB_PASSWORD", "DB_MIGRATION_PASSWORD"]
        .iter()
        .any(|name| values.get(*name).map(String::as_str) == Some(OLD_DATABASE_PASSWORD))
        .then(|| {
            format!(
                "The development database still uses the old password {OLD_DATABASE_PASSWORD:?}, kept in {} because its volume was made with it. To rotate it, change both roles' passwords in Postgres (ALTER ROLE) and in that file, or start over with misty dev server down --volumes and delete the file.",
                environment::root(workspace).join("database.env").display()
            )
        })
}

const DEVELOPMENT_SECRETS: [&str; 4] = [
    "DB_PASSWORD",
    "DB_MIGRATION_PASSWORD",
    "LIVEKIT_API_SECRET",
    "MISTY_OPERATOR_TOKEN",
];

pub(super) fn set_lan_address() -> bool {
    match lan_address() {
        Some(address) => {
            env::set_var("MISTY_DEV_LAN_IP", address);
            true
        }
        None => {
            env::set_var("MISTY_DEV_LAN_IP", "127.0.0.1");
            false
        }
    }
}

fn lan_address() -> Option<String> {
    ["en0", "en1"].iter().find_map(|interface| {
        let output = std::process::Command::new("ipconfig")
            .args(["getifaddr", interface])
            .output()
            .ok()?;
        let address = String::from_utf8(output.stdout).ok()?.trim().to_owned();
        (output.status.success() && address.parse::<std::net::Ipv4Addr>().is_ok())
            .then_some(address)
    })
}

pub(super) fn ensure_dev_compose_env(workspace: &Workspace) {
    pin_server_version(workspace).ok();
    if env::var("MISTY_DEV_LAN_IP").is_err() {
        set_lan_address();
    }
}

pub fn down(workspace: &Workspace, volumes: bool) -> Result<()> {
    ensure_dev_compose_env(workspace);
    development_down_command(volumes).run(&workspace.server)
}

pub(super) fn development_up_command(build: bool) -> CommandSpec {
    let mut command = development_compose().arg("up");
    if build {
        command = command.arg("--build");
    }
    command.args(["--remove-orphans", "--detach"])
}

pub(super) fn development_down_command(volumes: bool) -> CommandSpec {
    let mut command = development_compose().arg("down");
    if volumes {
        command = command.arg("--volumes");
    }
    command.arg("--remove-orphans")
}

pub fn logs(workspace: &Workspace, service: Option<&str>, follow: bool, tail: u32) -> Result<()> {
    ensure_dev_compose_env(workspace);
    let mut command = development_compose().args(["logs", "--tail", &tail.to_string()]);
    if follow {
        command = command.arg("--follow");
    }
    if let Some(service) = service {
        if service.starts_with('-') {
            bail!("invalid service name");
        }
        command = command.arg(if service == "api" {
            "misty-api"
        } else {
            service
        });
    }
    command.run(&workspace.server)
}

pub fn validate_development_secrets(workspace: &Workspace) -> Result<()> {
    let values = environment::read(workspace)?;
    for name in DEVELOPMENT_SECRETS {
        required_map_value(&values, name)?;
    }
    Ok(())
}

pub(super) fn diagnostic_secrets(workspace: &Workspace) -> Result<Vec<String>> {
    Ok(environment::effective(workspace)?
        .into_iter()
        .filter(|(name, _)| {
            ["TOKEN", "SECRET", "KEY", "PASSWORD", "PEPPER", "SALT"]
                .iter()
                .any(|part| name.contains(part))
        })
        .map(|(_, value)| value)
        .collect())
}

use super::*;

pub fn validate(workspace: &Workspace) -> Result<()> {
    read_cli_files(workspace)?;
    let problems = problems(workspace)?;
    if !problems.is_empty() {
        bail!(
            "server settings need attention:\n- {}",
            problems.join("\n- ")
        );
    }
    Ok(())
}

pub fn problems(workspace: &Workspace) -> Result<Vec<String>> {
    let mut values = effective(workspace)?;
    let base = root(workspace);
    let conf = conf_path(workspace);
    let policy = policy(workspace);
    for (name, value) in &policy {
        if is_server_name(name) {
            values.insert(name.clone(), value.clone());
        }
    }
    let mut problems = policy_problems(&policy, &conf, false);
    let owners = ownership()?;
    let blank = |name: &str| values.get(name).is_none_or(|value| value.trim().is_empty());
    for &(name, how) in REQUIRED {
        if blank(name) {
            problems.push(format!(
                "{name} is missing: it goes in {} ({how})",
                base.join(owners[name]).display()
            ));
        }
    }
    let email = policy.get("MISTY_EMAIL").map(|value| value.trim()) == Some("on");
    problems.extend(setting_problems(&values, &base, &conf, false, email));
    let mailjet = base.join("mailjet.env");
    for name in EMAIL_SECRETS {
        if email && blank(name) {
            problems.push(format!(
                "{name} is missing: it goes in {} while MISTY_EMAIL=on (misty dev env set {name})",
                mailjet.display()
            ));
        }
        if !email && !blank(name) {
            problems.push(format!(
                "{name} is set while MISTY_EMAIL isn't on: delete it from {}, or set MISTY_EMAIL=on in {} under [server]",
                mailjet.display(),
                conf.display()
            ));
        }
    }
    problems.extend(leftover_problems(workspace)?);

    if let Err(error) = validate_images(
        values.get("MISTY_API_IMAGE").map(String::as_str),
        values.get("MISTY_TOOLS_IMAGE").map(String::as_str),
    ) {
        problems.push(error.to_string());
    }
    Ok(problems)
}

fn leftover_problems(workspace: &Workspace) -> Result<Vec<String>> {
    let base = root(workspace);
    let conf = conf_path(workspace);
    let mut problems = Vec::new();
    for (file, reason) in LEFTOVER_FILES {
        let path = base.join(file);
        if path.exists() {
            problems.push(format!("{} is left over: {reason}", path.display()));
        }
    }
    for (file, name, _) in names_in_files(workspace)? {
        if LEFTOVER_FILES.iter().any(|(leftover, _)| *leftover == file) {
            continue;
        }
        let path = base.join(&file);
        if is_server_name(&name) {
            problems.push(format!(
                "{name} goes in {} under [server], not in {}: misty dev setup server moves it",
                conf.display(),
                path.display()
            ));
        } else if let Some(reason) = removed(&name) {
            problems.push(format!(
                "{name} is no longer a server setting ({reason}): delete it from {}",
                path.display()
            ));
        }
    }
    for name in REMOVED_IN_SHELL {
        if env::var_os(name).is_some() {
            problems.push(format!(
                "{name} is set in the shell; it is no longer a server setting ({}): unset it",
                removed(name).unwrap_or_default()
            ));
        }
    }
    Ok(problems)
}

pub fn policy_problems(
    policy: &BTreeMap<String, String>,
    conf: &Path,
    production: bool,
) -> Vec<String> {
    let place = format!("{} under [server]", conf.display());
    let value = |name: &str| {
        policy
            .get(name)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    };
    let mut problems = Vec::new();
    for &(name, need, hint) in SERVER_SETTINGS {
        let wanted = match need {
            Need::Always => true,
            Need::Development => !production,
            Need::Production => production,
            Need::Optional => false,
        };
        let Some(found) = value(name) else {
            if wanted {
                problems.push(format!("{name} is missing: set it in {place} ({hint})"));
            }
            continue;
        };
        let fits = match name {
            "MISTY_URL" => valid_hostname(name, &found.to_lowercase()).is_ok(),
            "MISTY_OWNER_EMAIL" => one_address(found),
            "MISTY_OPEN_SIGNUP" | "MISTY_EMAIL" => matches!(found, "on" | "off"),
            "MISTY_SIGNUP_LIMITS" | "MISTY_SPACE_LEVELS" => {
                found == "unlimited"
                    || serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(found)
                        .is_ok()
            }
            "MISTY_MIN_APP_VERSION" => valid_version(found),
            port if port.ends_with("_PORT") => found.parse::<u16>().is_ok_and(|port| port > 0),
            _ => true,
        };
        if !fits {
            problems.push(format!("{name} in {place} must be {hint}, not {found:?}"));
        }
    }
    let owners = ownership().unwrap_or_default();
    for name in policy.keys() {
        if let Some(file) = owners.get(name.as_str()) {
            problems.push(format!(
                "{name} goes in .env/server/{file}, not in {place}: delete it from here and put it there"
            ));
        } else if let Some(reason) = removed(name) {
            problems.push(format!(
                "{name} is no longer a server setting ({reason}): delete it from {place}"
            ));
        } else if crate::misty_conf::looks_secret(name) {
            problems.push(format!(
                "{name} looks like a secret, and misty.conf holds none: move it from {place} to a file in .env/server"
            ));
        }
    }
    problems
}

fn setting_problems(
    values: &BTreeMap<String, String>,
    base: &Path,
    conf: &Path,
    production: bool,
    email: bool,
) -> Vec<String> {
    let owners = ownership().unwrap_or_default();
    let value = |name: &str| {
        values
            .get(name)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    };
    let mut problems = Vec::new();
    for &(name, need, hint) in PROVIDER_SETTINGS {
        let wanted = match need {
            Need::Always => true,
            Need::Development => !production,
            Need::Production => production,
            Need::Optional => false,
        };
        let place = owners
            .get(name)
            .map(|file| base.join(file).display().to_string())
            .unwrap_or_default();
        let Some(found) = value(name) else {
            if wanted {
                problems.push(format!("{name} is missing: it goes in {place} ({hint})"));
            }
            continue;
        };
        let fits = match name {
            "R2_ENDPOINT" => url::Url::parse(found).is_ok_and(|url| url.scheme() == "https"),
            port if port.ends_with("_PORT") => found.parse::<u16>().is_ok_and(|port| port > 0),
            _ => true,
        };
        if !fits {
            problems.push(format!("{name} in {place} must be {hint}, not {found:?}"));
        }
    }
    let oauth = base.join("oauth.env").display().to_string();
    match (value("GOOGLE_CLIENT_ID"), value("GOOGLE_CLIENT_SECRET")) {
        (Some(_), None) => problems.push(format!(
            "GOOGLE_CLIENT_SECRET is missing: it goes in {oauth} when GOOGLE_CLIENT_ID is set (misty dev env set GOOGLE_CLIENT_SECRET)"
        )),
        (None, Some(_)) => problems.push(format!(
            "GOOGLE_CLIENT_ID is missing: it goes in {oauth} when GOOGLE_CLIENT_SECRET is set (misty dev env set GOOGLE_CLIENT_ID)"
        )),
        _ => {}
    }
    let mailjet = base.join("mailjet.env").display().to_string();
    match (email, value("MISTY_EMAIL_FROM")) {
        (true, None) => problems.push(format!(
            "MISTY_EMAIL_FROM is missing: it goes in {mailjet} while MISTY_EMAIL=on (the address email is sent from)"
        )),
        (true, Some(from)) if !one_address(from) => problems.push(format!(
            "MISTY_EMAIL_FROM in {mailjet} must be one email address, not {from:?}"
        )),
        (false, Some(_)) => problems.push(format!(
            "MISTY_EMAIL_FROM is set while MISTY_EMAIL isn't on: delete it from {mailjet}, or set MISTY_EMAIL=on in {} under [server]",
            conf.display()
        )),
        _ => {}
    }
    problems
}

pub(super) fn one_address(value: &str) -> bool {
    let email = value.trim();
    email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !domain.contains('@')
    }) && !email.chars().any(char::is_whitespace)
}

const PUBLISHED_API_IMAGE: &str = "ghcr.io/misty-org/misty-server-api:";
const PUBLISHED_TOOLS_IMAGE: &str = "ghcr.io/misty-org/misty-server-tools:";

pub(super) fn validate_images(api: Option<&str>, tools: Option<&str>) -> Result<()> {
    let api = api.filter(|value| !value.is_empty());
    let tools = tools.filter(|value| !value.is_empty());
    for (name, value, example) in [
        ("MISTY_API_IMAGE", api, PUBLISHED_API_IMAGE),
        ("MISTY_TOOLS_IMAGE", tools, PUBLISHED_TOOLS_IMAGE),
    ] {
        if value
            .is_some_and(|image| image.chars().any(char::is_whitespace) || image.contains("://"))
        {
            bail!("{name} must be an image reference such as {example}<commit SHA>, without a scheme or spaces");
        }
    }
    let tag = |image: &str, prefix: &str| {
        image
            .strip_prefix(prefix)
            .map(|rest| rest.split('@').next().unwrap_or(rest).to_owned())
    };
    if let (Some(Some(api)), Some(Some(tools))) = (
        api.map(|image| tag(image, PUBLISHED_API_IMAGE)),
        tools.map(|image| tag(image, PUBLISHED_TOOLS_IMAGE)),
    ) {
        if api != tools {
            bail!("MISTY_API_IMAGE and MISTY_TOOLS_IMAGE must be the same misty-server release");
        }
    }
    Ok(())
}

fn valid_hostname(name: &str, host: &str) -> Result<()> {
    let label = |label: &str| {
        let bytes = label.as_bytes();
        (1..=63).contains(&bytes.len())
            && bytes
                .iter()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
            && bytes.first() != Some(&b'-')
            && bytes.last() != Some(&b'-')
    };
    if host.len() > 253 || !host.contains('.') || !host.split('.').all(label) {
        bail!("{name} must be a DNS name such as cloud.misty.example, without scheme or path");
    }
    Ok(())
}

pub fn check(workspace: &Workspace) -> Result<()> {
    validate(workspace)?;
    println!("Server settings are valid.");
    Ok(())
}

pub fn status(workspace: &Workspace) -> Result<()> {
    let values = read(workspace)?;
    let policy = policy(workspace);
    println!("Server settings");
    println!("  {} [server]", conf_path(workspace).display());
    for name in server_names() {
        let state = match policy.get(name) {
            Some(value) if !value.trim().is_empty() => "set",
            Some(_) => "empty",
            None => "unset",
        };
        println!("    {name:<48} {state}");
    }
    for spec in FILES {
        println!("  {}", spec.path);
        for name in spec.names {
            let state = match values.get(*name) {
                Some(value) if !value.trim().is_empty() => "set",
                Some(_) => "empty",
                None => "unset",
            };
            println!("    {name:<48} {state}");
        }
    }
    let problems = problems(workspace)?;
    if problems.is_empty() {
        println!("  required values                    ready");
    } else {
        println!("  needs attention");
        for problem in problems {
            println!("    {problem}");
        }
    }
    Ok(())
}

fn valid_version(version: &str) -> bool {
    let (core, suffix) = match version.split_once('-') {
        Some((core, suffix)) => (core, Some(suffix)),
        None => (version, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        && suffix.is_none_or(|suffix| {
            !suffix.is_empty()
                && suffix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_versions_are_validated() {
        for good in ["0.1.0", "12.0.3", "1.2.3-rc.1"] {
            assert!(valid_version(good), "{good}");
        }
        for bad in ["1.2", "v1.2.3", "1.2.3-", "1.2.3-rc_1", "1..3"] {
            assert!(!valid_version(bad), "{bad}");
        }
    }
}

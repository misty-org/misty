use super::*;

#[cfg_attr(not(unix), allow(unused_variables))]
pub(super) fn require_private_file(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path)?.permissions().mode() & 0o077;
        if mode != 0 {
            bail!(
                "{} must not be accessible by group or others",
                path.display()
            );
        }
    }
    Ok(())
}

#[cfg_attr(not(unix), allow(unused_variables))]
pub(super) fn secure_directories(root: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for entry in WalkDir::new(root).min_depth(0).follow_links(false) {
            let entry = entry?;
            if entry.file_type().is_dir() {
                fs::set_permissions(entry.path(), fs::Permissions::from_mode(0o700))?;
            }
        }
    }
    Ok(())
}

pub fn set(workspace: &Workspace, name: &str, value: &str) -> Result<()> {
    if value.contains(['\n', '\r', '\0']) {
        bail!("environment values must be single-line");
    }
    refuse_retired(name)?;
    if is_server_name(name) {
        bail!(
            "{name} goes in {} under [server], not in a .env file",
            conf_path(workspace).display()
        );
    }
    if let Some(reason) = removed(name) {
        bail!("{name} is no longer a server setting: {reason}");
    }
    let owners = ownership()?;
    let relative = owners.get(name).context("unknown environment setting")?;
    let path = root(workspace).join(relative);
    let contents = match fs::read_to_string(&path) {
        Ok(contents) => {
            require_private_file(&path)?;
            contents
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let mut lines: Vec<String> = contents
        .lines()
        .filter(|line| {
            line.split_once('=').is_none_or(|(key, _)| {
                key.trim()
                    .strip_prefix("export ")
                    .unwrap_or(key.trim())
                    .trim()
                    != name
            })
        })
        .map(str::to_owned)
        .collect();
    if value.contains('\'') {
        bail!("environment values cannot contain a single quote");
    }
    lines.push(format!("{name}='{value}'"));
    fs::create_dir_all(path.parent().context("environment path has no parent")?)?;
    secure_directories(&root(workspace))?;
    use std::io::Write;
    let mut temporary =
        tempfile::NamedTempFile::new_in(path.parent().context("environment path has no parent")?)?;
    temporary.write_all(format!("{}\n", lines.join("\n")).as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist(&path).map_err(|e| e.error)?;
    Ok(())
}

pub(super) fn init_cli_files(workspace: &Workspace) -> Result<()> {
    let root = cli_root(workspace);
    for name in ["common.env", "release.env", "cloudflare.env"] {
        let path = root.join(name);
        if path.exists() {
            require_private_file(&path)?;
        }
    }
    if root.exists() {
        secure_directories(&root)?;
    }
    Ok(())
}

pub(super) fn read_cli_files(workspace: &Workspace) -> Result<BTreeMap<String, String>> {
    read_selected_cli_files(workspace, &["common.env", "release.env", "cloudflare.env"])
}

pub fn read_selected_cli_files(
    workspace: &Workspace,
    files: &[&str],
) -> Result<BTreeMap<String, String>> {
    let old = workspace.cli.join(".env");
    if !cfg!(test) && old.is_dir() {
        bail!(
            "{} is no longer read: move its files into {} and delete it",
            old.display(),
            cli_root(workspace).display()
        );
    }
    let root = cli_root(workspace);
    if root.is_dir() {
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            if entry.path().extension().is_some_and(|ext| ext == "env")
                && !["common.env", "release.env", "cloudflare.env"]
                    .into_iter()
                    .chain(RETIRED_CLIENT_FILES)
                    .any(|file| entry.file_name().to_string_lossy() == file)
            {
                bail!("unknown CLI environment file: {}", entry.path().display());
            }
        }
    }
    let mut values = BTreeMap::new();
    for &file in files {
        let path = root.join(file);
        if !path.exists() {
            continue;
        }
        require_private_file(&path)?;
        let contents = fs::read_to_string(&path)
            .with_context(|| format!("could not read {}", path.display()))?;
        for item in dotenvy::from_read_iter(contents.as_bytes()) {
            let (name, value) = item.map_err(|_| {
                anyhow::anyhow!("could not parse {} (values omitted)", path.display())
            })?;
            let expected = cli_owner(&name)?;
            if expected != file {
                bail!(
                    "{name} belongs in {expected}, not {file}, in {}",
                    root.display()
                );
            }
            if values.insert(name.clone(), value).is_some() {
                bail!("{name} is defined more than once in the CLI environment");
            }
        }
    }
    Ok(values)
}

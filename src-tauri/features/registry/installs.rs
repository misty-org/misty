use serde::Serialize;

fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only a profile's window can do this.".into())
    }
}

fn plain(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 120
        && !part.starts_with(['-', '.'])
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn env_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
}

fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedLaunch {
    command: String,
    args: Vec<String>,
}

#[tauri::command]
pub fn registry_mcp_keys(
    webview: tauri::Webview,
    server: String,
    values: Vec<(String, String)>,
) -> Result<Option<KeyedLaunch>, String> {
    person_window(&webview)?;
    let file = write_mcp_keys(&server, &values)?;
    if file.is_empty() {
        return Ok(None);
    }
    let program = crate::app::workers::program()?;
    Ok(Some(KeyedLaunch {
        command: program.to_string_lossy().into_owned(),
        args: vec!["env".into(), file],
    }))
}

fn write_mcp_keys(server: &str, values: &[(String, String)]) -> Result<String, String> {
    if !plain(server)
        || values
            .iter()
            .any(|(name, value)| !env_name(name) || value.contains('\0'))
    {
        return Err("Those keys can't be kept.".into());
    }
    let folder = file_access::paths::misty_root_dir()
        .ok_or_else(|| "Misty has no data folder.".to_owned())?
        .join(".env")
        .join("client")
        .join("mcp");
    let file = folder.join(format!("{server}.env"));
    if values.is_empty() {
        if file_access::fs::exists(&file) {
            file_access::fs::remove_file(&file).map_err(|error| error.to_string())?;
        }
        return Ok(String::new());
    }
    file_access::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let text: String = values
        .iter()
        .map(|(name, value)| format!("{name}={}\n", quoted(value)))
        .collect();
    file_access::fs::write(&file, text).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file_access::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700));
        file_access::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))
            .map_err(|error| error.to_string())?;
    }
    Ok(file.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "installs_tests.rs"]
mod installs_tests;

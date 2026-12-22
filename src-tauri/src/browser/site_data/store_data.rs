use crate::browser::*;

pub(crate) fn store_data_directory(store: Option<&str>) -> Result<PathBuf, String> {
    data_store_identifier(store)?;
    let home = ::files::paths::misty_home_dir().ok_or("Misty's data folder is unavailable.")?;
    let path = crate::browser::site_data::profile_store::store_home(&home, store)?;
    ::files::fs::create_dir_all(&path).map_err(|error| error.to_string())?;
    Ok(path)
}

pub(crate) fn with_store_data(
    builder: tauri::WebviewBuilder<tauri::Wry>,
    app: &AppHandle,
    store: Option<&str>,
) -> Result<tauri::WebviewBuilder<tauri::Wry>, String> {
    let builder = builder.data_directory(store_data_directory(store)?);
    Ok(builder)
}

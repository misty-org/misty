// The webview supplies only a suffix and the person's draft. No plugin or
// renderer path can choose where the document is written.
use super::{blocking, failed, gated, person_window};
use std::{ffi::OsString, io::Write, path::Path};
use tauri::Webview;
use tauri_plugin_dialog::DialogExt;

fn suggested_name(extension: &str) -> Result<String, String> {
    let suffix = extension.strip_prefix('.').unwrap_or("");
    if extension.len() > 64
        || !suffix.split('.').all(|section| {
            !section.is_empty()
                && section
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'-'))
        })
    {
        return Err("Invalid file type.".into());
    }
    Ok(format!("Untitled{extension}"))
}

fn save_new(path: &Path, content: &str) -> Result<(), String> {
    let (directory, name) =
        gated::parent(path, ::files::Access::Write).map_err(|e| failed(path, e))?;
    let part = OsString::from(format!(".misty-{}.part", uuid::Uuid::new_v4().simple()));
    let mut file = directory.create_file(&part).map_err(|e| failed(path, e))?;
    let result = file
        .write_all(content.as_bytes())
        .and_then(|_| file.sync_all());
    drop(file);
    let result =
        result.and_then(|_| ::files::disk::place::rename_new(&directory, &part, &directory, &name));
    if let Err(error) = result {
        let _ = directory.remove_file(&part);
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            return Err("A file with this name exists. Choose a new name.".into());
        }
        return Err(failed(path, error));
    }
    Ok(())
}

#[tauri::command]
pub async fn files_save_new_text(
    webview: Webview,
    extension: String,
    content: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    let suggestion = suggested_name(&extension)?;
    if content.len() > 4 * 1024 * 1024 || content.contains('\0') {
        return Err("Save text files up to 4 MB.".into());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    webview
        .dialog()
        .file()
        .set_parent(&webview.window())
        .set_title("Save a new file")
        .set_file_name(suggestion)
        .save_file(move |path| {
            let _ = tx.send(path);
        });
    let Some(path) = rx.await.map_err(|_| "The save dialog was interrupted.")? else {
        return Ok(false);
    };
    let path = path.into_path().map_err(|_| "Choose a local file.")?;
    if !path.is_absolute() {
        return Err("Choose a local file.".into());
    }
    blocking(move || save_new(&path, &content)).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restricts_the_suggestion_to_a_safe_suffix() {
        assert_eq!(
            suggested_name(".diagram.json").unwrap(),
            "Untitled.diagram.json"
        );
        for extension in [
            "../x",
            "txt",
            "..txt",
            ".a/../b",
            ".a\\b",
            ".",
            "..",
            ".x\u{202e}",
        ] {
            assert!(suggested_name(extension).is_err());
        }
    }

    #[test]
    fn writes_only_new_files_without_agent_grants_or_leftover_parts() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("draft.md");
        save_new(&path, "notes ☁\n").unwrap();
        assert!(save_new(&path, "replace").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "notes ☁\n");
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
    }
}

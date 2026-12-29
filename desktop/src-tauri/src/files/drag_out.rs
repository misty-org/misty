//! Dragging files out of Misty into other apps: once a drag of local items leaves the window, the
//! system's own drag takes over with the files themselves, so Finder, Explorer, a mail or a chat app
//! gets them as if they came from the system's file manager. Only files Files may read go.
#[cfg(any(target_os = "macos", windows))]
use tauri::Manager;
use tauri::{Runtime, Webview};

#[tauri::command]
pub async fn files_drag_out<R: Runtime>(
    webview: Webview<R>,
    paths: Vec<String>,
) -> Result<(), String> {
    super::person_window(&webview)?;
    #[cfg(any(target_os = "macos", windows))]
    {
        let paths: Vec<std::path::PathBuf> = super::asked_paths(&paths)?
            .into_iter()
            .filter(|path| super::files_gate::stat(path).is_ok())
            .collect();
        let Some(first) = paths.first() else {
            return Err("There's nothing here to drag.".into());
        };
        let picture = picture(first)?;
        let window = webview.window();
        let app = webview.app_handle().clone();
        let (sent, started) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let begun = drag::start_drag(
                &window,
                drag::DragItem::Files(paths),
                drag::Image::Raw(picture),
                |_, _| {},
                drag::Options::default(),
            );
            let _ = sent.send(begun.map_err(|error| error.to_string()));
        })
        .map_err(|error| error.to_string())?;
        started
            .await
            .map_err(|_| "The drag didn't start.".to_string())?
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = paths;
        Err("Dragging files out to other apps isn't supported under GTK4 on Linux yet.".into())
    }
}

#[cfg(any(target_os = "macos", windows))]
fn picture(file: &std::path::Path) -> Result<Vec<u8>, String> {
    crate::project::open_app::program_icon::program_icon_png(file)
        .ok_or_else(|| "This file's icon couldn't be drawn.".to_owned())
}

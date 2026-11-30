//! Dragging files out of Misty into other apps: once a drag of local items leaves the window, the
//! system's own drag takes over with the files themselves, so Finder, Explorer, a mail or a chat app
//! gets them as if they came from the system's file manager. Only files Files may read go.
use tauri::{Manager, Runtime, Webview};

#[tauri::command]
pub async fn files_drag_out<R: Runtime>(
    webview: Webview<R>,
    paths: Vec<String>,
) -> Result<(), String> {
    #[cfg(any(target_os = "macos", windows))]
    {
        let label = webview.label().to_owned();
        if !crate::browser::app_windows::is_person_window(&label) {
            return Err("Only Misty's own windows drag files out.".into());
        }
        let paths: Vec<std::path::PathBuf> = super::asked_paths(&paths)?
            .into_iter()
            .filter(|path| super::gated::stat(path).is_ok())
            .collect();
        let Some(first) = paths.first() else {
            return Err("There's nothing here to drag.".into());
        };
        let picture = crate::project::open_app::program_icon::program_icon_png(first)
            .ok_or("This file's icon couldn't be drawn.")?;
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
        let _ = (webview, paths);
        Err("Dragging files out comes to this system later.".into())
    }
}

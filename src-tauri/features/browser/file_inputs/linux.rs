use gtk::glib;
use tauri::Webview;
use webkit2gtk::{FileChooserRequestExt, WebViewExt};

pub(super) fn install(page: &Webview) -> Result<(), String> {
    let owner = page.clone();
    page.with_webview(move |platform| {
        let owner = owner.clone();
        platform.inner().connect_run_file_chooser(move |_, request| {
            let Some(person) = super::person_of(&owner) else {
                return false;
            };
            let accept = request
                .mime_types()
                .into_iter()
                .map(|kind| kind.to_string())
                .collect();
            let pick = super::pick_for(request.selects_multiple(), false, accept);
            let request = request.clone();
            glib::MainContext::default().spawn_local(async move {
                let paths = crate::files::pick::pick(&person, pick)
                    .await
                    .unwrap_or_default();
                if paths.is_empty() {
                    request.cancel();
                    return;
                }
                let names: Vec<String> = paths
                    .iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                request.select_files(&names);
            });
            true
        });
    })
    .map_err(|error| error.to_string())
}

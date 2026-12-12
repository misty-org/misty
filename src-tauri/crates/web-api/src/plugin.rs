use crate::{Request, WebAPI, WebAPIError};
use serde_json::Value;
use tauri::{
    plugin::{Builder, TauriPlugin},
    AppHandle, Manager, Runtime, State, Webview,
};

pub fn init<R, F>(create: F) -> TauriPlugin<R>
where
    R: Runtime,
    F: FnOnce(&AppHandle<R>) -> WebAPI + Send + 'static,
{
    Builder::new("web-api")
        .invoke_handler(tauri::generate_handler![call])
        .setup(move |app, _api| {
            app.manage(create(app));
            Ok(())
        })
        .build()
}

#[tauri::command]
async fn call<R: Runtime>(
    webview: Webview<R>,
    web_api: State<'_, WebAPI>,
    request: Request,
) -> Result<Value, WebAPIError> {
    let page_url = webview
        .url()
        .map_err(|_| WebAPIError::security("The page has no committed URL."))?;
    web_api.dispatch(webview.label(), &page_url, request).await
}

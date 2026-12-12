use serde_json::{json, Value};
use tauri::Webview;
use webview2_com::DevToolsProtocolEventReceivedEventHandler;
use windows::core::HSTRING;

use crate::browser::pages::windows::webview2::{cdp, owned_string};

const OPENED: &str = "Page.fileChooserOpened";

pub(super) fn install(page: &Webview) -> Result<(), String> {
    let owner = page.clone();
    page.with_webview(move |platform| {
        // SAFETY: the controller is live during this UI-thread callback.
        let Ok(core) = (unsafe { platform.controller().CoreWebView2() }) else {
            return;
        };
        let owner = owner.clone();
        let handler =
            DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                // SAFETY: event arguments are valid for the handler's duration.
                let Some(parameters) =
                    (unsafe { owned_string(|value| args.ParameterObjectAsJson(value)) })
                else {
                    return Ok(());
                };
                let Ok(parameters) = serde_json::from_str::<Value>(&parameters) else {
                    return Ok(());
                };
                let Some(node) = parameters["backendNodeId"].as_i64() else {
                    return Ok(());
                };
                let multiple = parameters["mode"].as_str() == Some("selectMultiple");
                let page = owner.clone();
                tauri::async_runtime::spawn(async move { answer(&page, node, multiple).await });
                Ok(())
            }));
        let mut token = Default::default();
        // SAFETY: as above.
        let _ = unsafe {
            core.GetDevToolsProtocolEventReceiver(&HSTRING::from(OPENED))
                .and_then(|receiver| {
                    receiver.add_DevToolsProtocolEventReceived(&handler, &mut token)
                })
        };
    })
    .map_err(|error| error.to_string())?;
    let page = page.clone();
    tauri::async_runtime::spawn(async move {
        let _ = cdp(&page, "Page.enable", &json!({})).await;
        let _ = cdp(
            &page,
            "Page.setInterceptFileChooserDialog",
            &json!({ "enabled": true }),
        )
        .await;
    });
    Ok(())
}

fn attribute(attributes: &[Value], name: &str) -> Option<String> {
    attributes
        .chunks(2)
        .find(|pair| pair.first().and_then(Value::as_str) == Some(name))
        .map(|pair| pair.get(1).and_then(Value::as_str).unwrap_or("").to_owned())
}

async fn answer(page: &Webview, node: i64, multiple: bool) {
    let Some(person) = super::person_of(page) else {
        return;
    };
    let described = cdp(page, "DOM.describeNode", &json!({ "backendNodeId": node }))
        .await
        .unwrap_or(Value::Null);
    let attributes = described["node"]["attributes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let accept = attribute(&attributes, "accept")
        .map(|accept| accept.split(',').map(str::to_owned).collect())
        .unwrap_or_default();
    let folders = attribute(&attributes, "webkitdirectory").is_some();
    let pick = super::pick_for(multiple, folders, accept);
    let paths = crate::files::pick::pick(&person, pick)
        .await
        .unwrap_or_default();
    if paths.is_empty() {
        return;
    }
    let files: Vec<String> = paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    let _ = cdp(
        page,
        "DOM.setFileInputFiles",
        &json!({ "files": files, "backendNodeId": node }),
    )
    .await;
}

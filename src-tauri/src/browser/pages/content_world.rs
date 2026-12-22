use tauri::Webview;

#[cfg(target_os = "macos")]
pub(crate) async fn evaluate_in_content_world(
    webview: Webview,
    world_name: &'static str,
    function_body: String,
) -> Result<String, String> {
    evaluate_in(webview, Some(world_name), function_body).await
}

#[cfg(windows)]
fn answer(
    result: Result<serde_json::Value, crate::browser::pages::windows::webview2::CdpError>,
) -> Result<String, String> {
    use serde_json::Value;
    match result {
        Ok(Value::String(value)) => Ok(value),
        Ok(Value::Null) => Ok("null".to_owned()),
        Ok(_) => Err("The page returned an invalid answer.".to_owned()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(target_os = "macos")]
async fn evaluate_in(
    webview: Webview,
    world_name: Option<&'static str>,
    function_body: String,
) -> Result<String, String> {
    use block2::RcBlock;
    use objc2::{rc::Retained, runtime::AnyObject, MainThreadMarker};
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::{WKContentWorld, WKWebView};
    use std::{cell::RefCell, collections::HashMap, sync::Mutex, time::Duration};

    thread_local! {
        static WORLDS: RefCell<HashMap<&'static str, Retained<WKContentWorld>>> = RefCell::new(HashMap::new());
    }
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let sender = Mutex::new(Some(sender));
    let finish = move |result: Result<String, String>| {
        if let Some(sender) = sender.lock().ok().and_then(|mut s| s.take()) {
            let _ = sender.send(result);
        }
    };
    let finish = std::sync::Arc::new(finish);
    let fail = finish.clone();
    webview
        .with_webview(move |platform_webview| unsafe {
            let Some(mtm) = MainThreadMarker::new() else {
                fail(Err("Page state must run on the main thread.".to_owned()));
                return;
            };
            let view: &WKWebView = &*platform_webview.inner().cast();
            let world = match world_name {
                Some(world_name) => WORLDS.with(|worlds| {
                    worlds
                        .borrow_mut()
                        .entry(world_name)
                        .or_insert_with(|| {
                            WKContentWorld::worldWithName(&NSString::from_str(world_name), mtm)
                        })
                        .clone()
                }),
                None => WKContentWorld::pageWorld(mtm),
            };
            let done = finish.clone();
            let handler = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
                let result = if !error.is_null() {
                    Err("The page could not run page-state code.".to_owned())
                } else if value.is_null() {
                    Ok("null".to_owned())
                } else if let Some(value) = (&*value).downcast_ref::<NSString>() {
                    Ok(value.to_string())
                } else {
                    Err("The page returned an invalid page state.".to_owned())
                };
                done(result);
            });
            view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(&function_body),
                None,
                None,
                &world,
                Some(&*handler),
            );
        })
        .map_err(|error| error.to_string())?;
    tokio::time::timeout(Duration::from_secs(10), receiver)
        .await
        .map_err(|_| "Page state timed out.".to_owned())?
        .map_err(|_| "Page state was canceled.".to_owned())?
}

#[cfg(windows)]
pub(crate) async fn evaluate_in_content_world(
    webview: Webview,
    world_name: &'static str,
    function_body: String,
) -> Result<String, String> {
    use crate::browser::pages::windows::webview2::{cdp, evaluate, CdpError};
    use serde_json::json;
    use std::{
        collections::HashMap,
        sync::{Mutex, OnceLock},
    };

    type Worlds = HashMap<(String, &'static str), (String, i64)>;
    static WORLDS: OnceLock<Mutex<Worlds>> = OnceLock::new();
    let worlds = WORLDS.get_or_init(Mutex::default);

    let tree = cdp(&webview, "Page.getFrameTree", &json!({})).await?;
    let frame = &tree["frameTree"]["frame"];
    let (frame_id, loader) = match (frame["id"].as_str(), frame["loaderId"].as_str()) {
        (Some(frame), Some(loader)) => (frame.to_owned(), loader.to_owned()),
        _ => return Err(CdpError::Invalid.into()),
    };
    let key = (webview.label().to_owned(), world_name);
    let cached = worlds
        .lock()
        .ok()
        .and_then(|worlds| worlds.get(&key).cloned())
        .filter(|(document, _)| *document == loader)
        .map(|(_, context)| context);
    let context = match cached {
        Some(context) => context,
        None => {
            let created = cdp(
                &webview,
                "Page.createIsolatedWorld",
                &json!({ "frameId": frame_id, "worldName": world_name, "grantUniveralAccess": false }),
            )
            .await?;
            let context = created["executionContextId"]
                .as_i64()
                .ok_or(CdpError::Invalid)?;
            if let Ok(mut worlds) = worlds.lock() {
                worlds.retain(|(view, _), _| view != webview.label());
                worlds.insert(key, (loader, context));
            }
            context
        }
    };
    let expression = format!("(async () => {{\n{function_body}\n}})()");
    answer(evaluate(&webview, expression, Some(context)).await)
}

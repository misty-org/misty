use crate::browser::*;

fn stacked() -> &'static Mutex<HashMap<String, Vec<String>>> {
    static STACKED: OnceLock<Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();
    STACKED.get_or_init(Default::default)
}

fn page_id(webview: &Webview) -> Option<&str> {
    webview.label().strip_prefix("misty-browser-")
}

pub(in crate::browser) fn is_stacked(webview: &Webview) -> bool {
    let Some(id) = page_id(webview) else {
        return false;
    };
    stacked().lock().is_ok_and(|windows| {
        windows
            .values()
            .any(|ids| ids.iter().any(|other| other == id))
    })
}

pub(in crate::browser) fn unstack(id: &str) {
    if let Ok(mut windows) = stacked().lock() {
        for ids in windows.values_mut() {
            ids.retain(|other| other != id);
        }
    }
}


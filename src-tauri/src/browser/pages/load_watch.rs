use crate::browser::*;

pub(in crate::browser) fn emit_location(
    app: &AppHandle,
    owner: &str,
    id: &str,
    webview: &str,
    reported: Option<&str>,
) {
    let view_url = app.get_webview(webview).and_then(|view| view.url().ok());
    let accepted = reported
        .and_then(|encoded| {
            percent_encoding::percent_decode_str(encoded)
                .decode_utf8()
                .ok()
        })
        .and_then(|decoded| Url::parse(&decoded).ok())
        .filter(|new| {
            matches!(new.scheme(), "http" | "https")
                && view_url
                    .as_ref()
                    .is_some_and(|view| view.origin() == new.origin())
        });
    if let Some(url) = accepted.or(view_url) {
        let event = BrowserPageEvent {
            id: id.to_owned(),
            url: url.to_string(),
            phase: "navigated",
        };
        let _ = app.emit_to(owner, "misty://browser-page", event);
    }
}

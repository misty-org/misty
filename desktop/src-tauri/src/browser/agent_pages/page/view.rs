use super::AgentPage;
use base64::Engine;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

const RING: &str = "misty-agent-ring";
const COOKIE_VALUE_LIMIT: usize = 4096;

fn ring_shown(shown: bool) -> String {
    format!(
        "(() => {{ const ring = document.getElementById('{RING}'); if (ring) ring.style.visibility = '{}'; }})()",
        if shown { "" } else { "hidden" }
    )
}

fn clip(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn described(cookie: &Value, hidden: bool) -> Value {
    let mut out = json!({
        "name": cookie["name"],
        "value": if hidden { "(kept from agents)" } else {
            clip(cookie["value"].as_str().unwrap_or(""), COOKIE_VALUE_LIMIT)
        },
        "domain": cookie["domain"],
        "path": cookie["path"],
        "httpOnly": cookie["httpOnly"] == true,
        "secure": cookie["secure"] == true,
    });
    if let Some(expires) = cookie["expires"]
        .as_f64()
        .filter(|expires| cookie["session"] != true && *expires > 0.0)
    {
        out["expires"] = json!(expires.round() as i64);
    }
    if let Some(policy) = cookie["sameSite"].as_str() {
        out["sameSite"] = json!(policy.to_ascii_lowercase());
    }
    out
}

fn applies(cookie: &Value, request: &Value, whole: bool) -> bool {
    let differs = |key: &str| {
        request[key]
            .as_str()
            .is_some_and(|asked| cookie[key].as_str() != Some(asked))
    };
    if !whole && (differs("name") || differs("path")) {
        return false;
    }
    request["domain"].as_str().is_none_or(|domain| {
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        let own = cookie["domain"].as_str().unwrap_or("").to_ascii_lowercase();
        let own = own.trim_start_matches('.');
        domain == own || domain.ends_with(&format!(".{own}"))
    })
}

fn same_site(request: &Value) -> Result<Option<&'static str>, String> {
    let asked = request["sameSite"].as_str().map(str::to_ascii_lowercase);
    match asked.as_deref() {
        None => Ok(None),
        Some("lax") => Ok(Some("Lax")),
        Some("strict") => Ok(Some("Strict")),
        Some("none") => Ok(Some("None")),
        Some(_) => Err("sameSite is Lax, Strict or None.".into()),
    }
}

#[derive(Clone, Default)]
struct Media {
    scheme: String,
    kind: String,
}

fn media() -> &'static Mutex<HashMap<String, Media>> {
    static MEDIA: OnceLock<Mutex<HashMap<String, Media>>> = OnceLock::new();
    MEDIA.get_or_init(Mutex::default)
}

pub(in crate::browser) fn forget(id: &str) {
    if let Ok(mut media) = media().lock() {
        media.remove(id);
    }
}

impl AgentPage {
    /// A picture of part of what the page shows, in the page's own pixels.
    pub(in crate::browser) async fn capture(
        &self,
        [x, y, width, height]: [f64; 4],
        image_width: f64,
        lossless: bool,
    ) -> Result<Value, String> {
        if ![x, y, width, height, image_width]
            .iter()
            .all(|n| n.is_finite())
            || width < 1.0
            || height < 1.0
        {
            return Err("Capture region is invalid.".into());
        }
        let metrics = self.cdp("Page.getLayoutMetrics", json!({})).await?;
        let at = |key: &str| metrics["cssVisualViewport"][key].as_f64().unwrap_or(0.0);
        let scale = image_width / width;
        let format = if lossless { "png" } else { "jpeg" };
        let mut params = json!({
            "format": format,
            "fromSurface": true,
            "clip": {
                "x": at("pageX") + x, "y": at("pageY") + y,
                "width": width, "height": height, "scale": scale,
            },
        });
        if !lossless {
            params["quality"] = json!(80);
        }
        let _ = self.evaluate(ring_shown(false)).await;
        let shot = self.cdp("Page.captureScreenshot", params).await;
        self.run(ring_shown(true));
        let shot = shot?;
        let data = shot["data"].as_str().ok_or("The page gave no picture.")?;
        Ok(json!({
            "dataUrl": format!("data:image/{format};base64,{data}"),
            "width": (width * scale).round(),
            "height": (height * scale).round(),
        }))
    }

    /// A picture of everything the page shows now, `width` pixels wide or as wide as it is.
    pub(in crate::browser) async fn picture(&self, width: Option<f64>) -> Result<String, String> {
        let metrics = self.cdp("Page.getLayoutMetrics", json!({})).await?;
        let size = |key: &str| metrics["cssVisualViewport"][key].as_f64().unwrap_or(0.0);
        let (full, height) = (size("clientWidth"), size("clientHeight"));
        let shot = self
            .capture([0.0, 0.0, full, height], width.unwrap_or(full), false)
            .await?;
        shot["dataUrl"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "The page gave no picture.".into())
    }

    /// Reads or changes cookies. `kept` says which of them the person lent: an agent may use
    /// those sign-ins, but never learns or changes what they are.
    pub(in crate::browser) async fn cookies(
        &self,
        request: Value,
        kept: impl Fn(&str) -> bool,
    ) -> Result<Value, String> {
        let lent = |cookie: &Value| cookie["domain"].as_str().is_some_and(&kept);
        let action = request["action"].as_str().unwrap_or("list");
        if action == "set" {
            let text = |key: &str, missing: &str| {
                request[key]
                    .as_str()
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| missing.to_owned())
            };
            let mut cookie = json!({
                "name": text("name", "A cookie needs a name.")?,
                "value": request["value"].as_str().unwrap_or(""),
                "domain": text("domain", "A cookie needs a domain.")?,
                "path": request["path"].as_str().unwrap_or("/"),
                "secure": request["secure"] == true,
                "httpOnly": request["httpOnly"] == true,
            });
            if lent(&cookie) {
                return Err(
                    "The person lent this site's sign-in. Its cookies can't be changed.".into(),
                );
            }
            if let Some(policy) = same_site(&request)? {
                cookie["sameSite"] = json!(policy);
            }
            if let Some(expires) = request["expires"].as_f64() {
                cookie["expires"] = json!(expires);
            }
            let set = self.cdp("Network.setCookie", cookie.clone()).await?;
            if set["success"] == false {
                return Err("The browser refused that cookie.".into());
            }
            return Ok(json!({"ok": true, "cookie": described(&cookie, false)}));
        }
        if !matches!(action, "list" | "get" | "delete" | "clear") {
            return Err("action is list, get, set, delete or clear.".into());
        }
        if action == "delete" && request["name"].as_str().is_none() {
            return Err("Name the cookie to delete.".into());
        }
        let all = self.cdp("Network.getAllCookies", json!({})).await?;
        let picked: Vec<&Value> = all["cookies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|cookie| applies(cookie, &request, action == "clear"))
            .collect();
        if matches!(action, "list" | "get") {
            let cookies: Vec<_> = picked
                .iter()
                .map(|cookie| described(cookie, lent(cookie)))
                .collect();
            return Ok(json!({"ok": true, "cookies": cookies}));
        }
        let mut removed = 0;
        for cookie in picked.into_iter().filter(|cookie| !lent(cookie)) {
            self.cdp(
                "Network.deleteCookies",
                json!({"name": cookie["name"], "domain": cookie["domain"], "path": cookie["path"]}),
            )
            .await?;
            removed += 1;
        }
        Ok(json!({"ok": true, "removed": removed}))
    }

    pub(in crate::browser) async fn emulate(&self, request: Value) -> Result<Value, String> {
        let mut now = media()
            .lock()
            .ok()
            .and_then(|media| media.get(self.id()).cloned())
            .filter(|_| request["reset"] != true)
            .unwrap_or_default();
        match request["colorScheme"].as_str() {
            Some(scheme @ ("dark" | "light")) => now.scheme = scheme.to_owned(),
            Some("no-preference") => now.scheme.clear(),
            Some(_) => return Err("colorScheme is light, dark or no-preference.".into()),
            None => {}
        }
        match request["media"].as_str() {
            Some("print") => now.kind = "print".to_owned(),
            Some("screen") => now.kind.clear(),
            Some(_) => return Err("media is screen or print.".into()),
            None => {}
        }
        self.cdp(
            "Emulation.setEmulatedMedia",
            json!({
                "media": now.kind,
                "features": [{"name": "prefers-color-scheme", "value": now.scheme}],
            }),
        )
        .await?;
        let or = |value: &str, empty: &str| {
            if value.is_empty() {
                empty.to_owned()
            } else {
                value.to_owned()
            }
        };
        let answer = json!({
            "ok": true,
            "colorScheme": or(&now.scheme, "no-preference"),
            "media": or(&now.kind, "screen"),
        });
        if let Ok(mut media) = media().lock() {
            media.insert(self.id().to_owned(), now);
        }
        Ok(answer)
    }

    /// Lays the page out at a size of its own, drawn to fit where it is shown.
    pub(in crate::browser) async fn resize(&self, size: Option<(f64, f64)>) -> Result<(), String> {
        let Some((width, height)) = size else {
            return self
                .cdp("Emulation.clearDeviceMetricsOverride", json!({}))
                .await
                .map(|_| ());
        };
        let room = self.tab()?.bounds;
        let scale = (room.width / width)
            .min(room.height / height)
            .clamp(0.05, 1.0);
        self.cdp(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": width.round(), "height": height.round(), "deviceScaleFactor": 0,
                "mobile": false, "scale": scale,
            }),
        )
        .await
        .map(|_| ())
    }

    pub(in crate::browser) async fn pdf(&self) -> Result<Vec<u8>, String> {
        let printed = self
            .cdp(
                "Page.printToPDF",
                json!({"printBackground": true, "preferCSSPageSize": true}),
            )
            .await?;
        let data = printed["data"].as_str().ok_or("The page made no PDF.")?;
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| "The page's PDF couldn't be read.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_are_picked_by_name_path_and_domain() {
        let cookie = json!({"name": "a", "path": "/", "domain": ".shop.example.com"});
        for (request, whole, expected) in [
            (json!({"name": "a"}), false, true),
            (json!({"name": "b"}), false, false),
            (json!({"name": "b"}), true, true),
            (json!({"domain": "www.shop.example.com"}), false, true),
            (json!({"domain": "example.com"}), false, false),
        ] {
            assert_eq!(applies(&cookie, &request, whole), expected, "{request}");
        }
    }

    #[test]
    fn a_lent_cookie_never_shows_its_value() {
        let cookie = json!({"name": "session", "value": "secret", "domain": "example.com"});
        assert!(described(&cookie, false).to_string().contains("secret"));
        assert!(!described(&cookie, true).to_string().contains("secret"));
    }
}

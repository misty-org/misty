use serde_json::{json, Value};

use crate::{rejected, PageHost};

const SIDE: std::ops::RangeInclusive<f64> = 200.0..=4000.0;

pub async fn emulate(host: &impl PageHost, input: &Value) -> Result<Value, String> {
    let sized = !input["width"].is_null() || !input["height"].is_null();
    let mut request = json!({});
    for field in ["colorScheme", "media", "reset"] {
        if !input[field].is_null() {
            request[field] = input[field].clone();
        }
    }
    if !sized && request.as_object().is_some_and(|fields| fields.is_empty()) {
        return Ok(rejected(
            "browser_emulate_invalid",
            "Give width and height, colorScheme, media or reset.",
        ));
    }
    if sized {
        let seen = host.call(None, "viewInfo", json!({}), false).await?;
        let width = input["width"]
            .as_f64()
            .or(seen["width"].as_f64())
            .unwrap_or(0.0);
        let height = input["height"]
            .as_f64()
            .or(seen["height"].as_f64())
            .unwrap_or(0.0);
        if !SIDE.contains(&width) || !SIDE.contains(&height) {
            return Ok(rejected(
                "browser_emulate_invalid",
                "width and height are between 200 and 4000 CSS pixels.",
            ));
        }
        if let Err(error) = host.resize(Some((width, height))).await {
            return Ok(rejected("browser_emulate_invalid", error));
        }
    } else if input["reset"] == true {
        let _ = host.resize(None).await;
    }
    let set = if request.as_object().is_some_and(|fields| !fields.is_empty()) {
        match host.emulate(request).await {
            Ok(set) => set,
            Err(error) => return Ok(rejected("browser_emulate_invalid", error)),
        }
    } else {
        Value::Null
    };
    host.sleep(100).await;
    let seen = host
        .call(None, "viewInfo", json!({}), false)
        .await
        .unwrap_or(Value::Null);
    let mut answer = json!({"ok": true});
    for field in ["width", "height", "colorScheme", "media"] {
        answer[field] = if seen[field].is_null() {
            set[field].clone()
        } else {
            seen[field].clone()
        };
    }
    Ok(answer)
}

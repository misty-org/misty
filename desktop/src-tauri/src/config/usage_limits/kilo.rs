use std::path::{Path, PathBuf};

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION};
use serde_json::Value;

use super::{net, title_case, Credits, HttpLimits, HttpProviderFailure, LimitWindow, KIND_OTHER};
use misty_core::run_env::non_empty_env;

const BALANCE_URL: &str = "https://api.kilo.ai/api/profile/balance";
const MAX_AUTH_FILE_BYTES: u64 = 256 * 1024;
const API_TIMEOUT_SECS: u64 = 10;

fn token_from_map(map: &serde_json::Map<String, Value>) -> Option<String> {
    for key in [
        "kilocodeToken",
        "accessToken",
        "access_token",
        "access",
        "apiKey",
        "api_key",
        "token",
        "key",
    ] {
        if let Some(tok) = map
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(tok.to_owned());
        }
    }
    None
}

pub(super) fn parse_auth_json(raw: &str) -> Option<String> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(trimmed).ok()?;
    let obj = value.as_object()?;
    for section in ["kilo", "kilocode", "kilo-code"] {
        if let Some(sub) = obj.get(section).and_then(Value::as_object) {
            if let Some(tok) = token_from_map(sub) {
                return Some(tok);
            }
        }
    }
    token_from_map(obj)
}

// Reads Kilo CLI's own fixed local auth file directly.
#[allow(clippy::disallowed_methods)]
fn read_auth_file(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_AUTH_FILE_BYTES {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    parse_auth_json(&raw)
}

fn read_channel_api_key() -> Option<String> {
    let provider = crate::config::channels::resolve_provider("kilo", None).ok()??;
    crate::config::provider_files::channel_field("kilo", &provider, "apiKey")
}

fn read_token() -> Option<String> {
    for key in ["KILO_API_KEY", "KILOCODE_API_KEY", "KILO_TOKEN"] {
        if let Some(tok) = non_empty_env(key) {
            return Some(tok);
        }
    }
    if let Some(raw) = non_empty_env("KILO_AUTH_CONTENT") {
        if let Some(tok) = parse_auth_json(&raw) {
            return Some(tok);
        }
    }
    if let Some(tok) = read_channel_api_key() {
        return Some(tok);
    }

    let home = crate::config::support::home_dir();
    let mut candidates = Vec::new();
    if let Some(dir) = non_empty_env("KILO_HOME") {
        candidates.push(crate::config::support::expand_user_path(&dir).join("auth.json"));
    }
    if let Some(xdg) = non_empty_env("XDG_CONFIG_HOME") {
        candidates.push(PathBuf::from(xdg).join("kilo").join("auth.json"));
    }
    if let Some(xdg) = non_empty_env("XDG_DATA_HOME") {
        candidates.push(PathBuf::from(xdg).join("kilo").join("auth.json"));
    }
    candidates.push(home.join(".config").join("kilo").join("auth.json"));
    candidates.push(
        home.join(".local")
            .join("share")
            .join("kilo")
            .join("auth.json"),
    );
    candidates.push(home.join(".kilocode").join("auth.json"));
    candidates.push(home.join(".kilocode").join("cli").join("config.json"));
    #[cfg(target_os = "macos")]
    candidates.push(
        home.join("Library")
            .join("Application Support")
            .join("kilo")
            .join("auth.json"),
    );
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = non_empty_env("APPDATA") {
            candidates.push(PathBuf::from(appdata).join("kilo").join("auth.json"));
        }
        if let Some(local) = non_empty_env("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join("kilo").join("auth.json"));
        }
    }

    for path in candidates {
        if let Some(tok) = read_auth_file(&path) {
            return Some(tok);
        }
    }
    None
}

fn number_value(value: Option<&Value>) -> Option<f64> {
    let raw = match value? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    raw.is_finite().then_some(raw)
}

pub(super) fn parse_balance(body: &Value) -> Option<HttpLimits> {
    let obj = body.as_object()?;
    let balance_obj = obj.get("balance").and_then(Value::as_object);
    let credits_usd = balance_obj
        .and_then(|b| number_value(b.get("credits").or_else(|| b.get("amount"))))
        .or_else(|| number_value(obj.get("creditBalance").or_else(|| obj.get("balance"))))?;

    let depleted = balance_obj
        .and_then(|b| b.get("isDepleted").or_else(|| b.get("is_depleted")))
        .or_else(|| obj.get("isDepleted"))
        .and_then(Value::as_bool)
        .unwrap_or(credits_usd <= 0.0);

    let plan = obj
        .get("passState")
        .or_else(|| obj.get("pass_state"))
        .or_else(|| obj.get("pass").and_then(|p| p.get("state")))
        .or_else(|| obj.get("plan"))
        .and_then(Value::as_str)
        .and_then(title_case);

    let windows = if depleted {
        vec![LimitWindow {
            id: "balance".into(),
            kind: KIND_OTHER.into(),
            label: Some("Credit balance".into()),
            used_percent: 100.0,
            window_seconds: None,
            resets_at: None,
            status: Some("rejected".into()),
        }]
    } else {
        Vec::new()
    };

    Some(HttpLimits {
        plan,
        windows,
        credits: Some(Credits {
            has_credits: credits_usd > 0.0,
            unlimited: false,
            balance: Some(format!("${:.2}", credits_usd.max(0.0))),
        }),
        using_overage: None,
        source: "Kilo Code API",
    })
}

pub async fn read_rate_limits() -> Result<HttpLimits, HttpProviderFailure> {
    let token = tokio::task::spawn_blocking(read_token).await.ok().flatten();
    let Some(token) = token else {
        return Err(HttpProviderFailure::NoCredentials(Some(
            "Sign in with kilo auth login or set KILO_API_KEY to see credit balance.".into(),
        )));
    };

    let mut headers = HeaderMap::new();
    let auth = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| HttpProviderFailure::SignedOut(Some("Kilo Code token is invalid.".into())))?;
    headers.insert(AUTHORIZATION, auth);
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

    let response = net::get_with_proxy_policy(BALANCE_URL, headers, API_TIMEOUT_SECS)
        .await
        .map_err(|err| match err {
            net::HttpFailure::Offline(detail) => HttpProviderFailure::Offline(detail),
            net::HttpFailure::Error(msg) => HttpProviderFailure::Error(msg),
        })?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(HttpProviderFailure::SignedOut(Some(
            "Kilo Code sign-in expired. Run kilo auth login to sign in again.".into(),
        )));
    }
    if status == 429 {
        return Err(HttpProviderFailure::Error(
            "Kilo Code usage is rate limited right now.".into(),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(HttpProviderFailure::Error(format!(
            "Kilo Code balance request failed (HTTP {status})."
        )));
    }
    let body: Value = response.json().await.map_err(|_| {
        HttpProviderFailure::Error("Kilo Code returned unreadable balance data.".into())
    })?;
    parse_balance(&body).ok_or_else(|| {
        HttpProviderFailure::Error("Kilo Code returned unexpected balance data.".into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_kilo_balance_without_leaking_account_identity() {
        let body = json!({
            "account": { "id": "acct_1", "email": "person@example.com" },
            "balance": { "credits": 14.25, "isDepleted": false },
            "passState": "pro_pass"
        });
        let parsed = parse_balance(&body).expect("parses");
        assert_eq!(parsed.plan.as_deref(), Some("Pro Pass"));
        assert!(parsed.windows.is_empty());
        assert_eq!(
            parsed.credits,
            Some(Credits {
                has_credits: true,
                unlimited: false,
                balance: Some("$14.25".into()),
            })
        );

        let empty = json!({ "balance": { "credits": 0, "isDepleted": true } });
        let depleted = parse_balance(&empty).expect("parses depleted");
        assert_eq!(depleted.windows.len(), 1);
        assert_eq!(depleted.windows[0].status.as_deref(), Some("rejected"));
    }

    #[test]
    fn parses_kilo_auth_json_shapes() {
        assert_eq!(
            parse_auth_json(r#"{"kilo":{"access":"kilo_pat_abc"}}"#).as_deref(),
            Some("kilo_pat_abc")
        );
        assert_eq!(
            parse_auth_json(r#"{"kilocodeToken":"kilo_pat_xyz"}"#).as_deref(),
            Some("kilo_pat_xyz")
        );
    }
}

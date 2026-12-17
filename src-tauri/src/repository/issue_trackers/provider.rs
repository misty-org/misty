// Adapted from Orca's Linear query documents, Jira Cloud authenticated request and
// issue search. Do not send API credentials to arbitrary hosts or follow redirects.
use super::{jira_request, linear_auth_header, StoredTrackerAuth};
use reqwest::{Client, Method, RequestBuilder};
use serde_json::{json, Value};

pub(super) const NETWORK: &str = "Couldn't reach the tracker. Check the connection and try again.";
const BAD: &str = "The tracker returned an invalid response.";
pub(super) fn client() -> Result<Client, String> {
    Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(25))
        .build()
        .map_err(|_| NETWORK.into())
}

pub(super) fn jira_site(input: &str) -> Result<String, String> {
    let value = input.trim().to_ascii_lowercase();
    let site = value.strip_suffix('/').unwrap_or(&value);
    let ok = site
        .strip_prefix("https://")
        .and_then(|s| s.strip_suffix(".atlassian.net"))
        .is_some_and(|s| atom(s) && s.len() <= 63 && !s.starts_with('-') && !s.ends_with('-'));
    if !ok {
        return Err("Use a Jira Cloud site such as https://your-team.atlassian.net.".into());
    }
    Ok(site.to_owned())
}

pub(super) fn atom(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(super) fn key(value: &str) -> bool {
    value.len() <= 96
        && value.split_once('-').is_some_and(|(code, id)| {
            code.bytes().any(|c| c.is_ascii_alphabetic())
                && !code.starts_with('_')
                && code.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                && !id.is_empty()
                && id.bytes().all(|c| c.is_ascii_digit())
        })
}

pub(super) fn jql(term: &str) -> String {
    if term.is_empty() {
        return "assignee = currentUser() ORDER BY updated DESC".into();
    }
    if key(term) {
        return format!(
            "key = \"{}\" ORDER BY updated DESC",
            term.to_ascii_uppercase()
        );
    }
    let escaped = term.replace('\\', "\\\\").replace('"', "\\\"");
    format!("summary ~ \"{escaped}\" ORDER BY updated DESC")
}

pub(super) async fn verify(auth: &StoredTrackerAuth) -> Result<String, String> {
    let client = client()?;
    let linear = auth.provider == "linear";
    let request = if linear {
        client
            .post("https://api.linear.app/graphql")
            .header(
                reqwest::header::AUTHORIZATION,
                linear_auth_header(&auth.access_token),
            )
            .json(&json!({"query":"query MistyTrackerIdentity { viewer { id displayName } }"}))
    } else {
        jira_request(&client, Method::GET, auth, "myself")?
    };
    let body = read(request).await?;
    let person = if linear {
        &body["data"]["viewer"]
    } else {
        &body
    };
    if person[if linear { "id" } else { "accountId" }]
        .as_str()
        .is_none_or(str::is_empty)
    {
        return Err(BAD.into());
    }
    Ok(person["displayName"]
        .as_str()
        .filter(|s| !s.is_empty() && !s.contains(&auth.access_token))
        .unwrap_or("Connected")
        .chars()
        .take(120)
        .collect())
}

// Centralize network errors. Never relay a provider response, token, or URL into logs or the UI.
pub(super) async fn read(request: RequestBuilder) -> Result<Value, String> {
    #[cfg(test)]
    let body = super::tests::reply(request.build().map_err(|_| NETWORK)?).await?;
    #[cfg(not(test))]
    let body: Value = {
        let mut response = request.send().await.map_err(|_| NETWORK)?;
        if !response.status().is_success() {
            return Err(match response.status().as_u16() {
                401 | 403 => "Access denied. Check the tracker account and permissions.",
                429 => "Too many requests. Try again in a moment.",
                _ => "The tracker rejected the request. Check the site or search terms.",
            }
            .into());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
            if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
                return Err("Too many results. Narrow the search.".into());
            }
            bytes.extend_from_slice(&chunk)
        }
        serde_json::from_slice(&bytes).map_err(|_| BAD)?
    };
    if body
        .get("errors")
        .is_some_and(|errors| !errors.is_null() && !errors.as_array().is_some_and(Vec::is_empty))
    {
        return Err(
            "The tracker couldn't complete the request. Check your access and search terms.".into(),
        );
    }
    Ok(body)
}

// Jira Cloud returns Atlassian Document Format. Render as plain text only.
pub(super) fn description(value: &Value) -> Option<String> {
    fn collect(node: &Value, out: &mut String, depth: usize) {
        if depth > 15 || out.len() > 16_384 {
            return;
        }
        if let Some(t) = node.as_str().or_else(|| node["text"].as_str()) {
            out.push_str(t)
        }
        if let Some(children) = node["content"].as_array() {
            for child in children {
                collect(child, out, depth + 1)
            }
        }
        if matches!(
            node["type"].as_str(),
            Some("paragraph" | "hardBreak" | "heading" | "listItem")
        ) {
            out.push('\n');
        }
    }
    let mut out = String::new();
    collect(value, &mut out, 0);
    (!out.trim().is_empty()).then(|| out.trim().chars().take(16_384).collect())
}

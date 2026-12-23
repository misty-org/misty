use std::sync::OnceLock;
use std::time::Duration;

fn client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    let built = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15")
        .build()
        .map_err(|error| error.to_string())?;
    Ok(CLIENT.get_or_init(|| built))
}

fn endpoint(
    engine: &str,
) -> Option<(
    &'static str,
    &'static str,
    Option<(&'static str, &'static str)>,
)> {
    match engine {
        "google" => Some((
            "https://suggestqueries.google.com/complete/search",
            "q",
            Some(("client", "firefox")),
        )),
        "bing" => Some(("https://api.bing.com/osjson.aspx", "query", None)),
        "brave" => Some(("https://search.brave.com/api/suggest", "q", None)),
        "ecosia" => Some((
            "https://ac.ecosia.org/autocomplete",
            "q",
            Some(("type", "list")),
        )),
        _ => None,
    }
}

#[tauri::command]
pub async fn browser_search_suggest(engine: String, query: String) -> Result<Vec<String>, String> {
    let query = query.trim();
    if query.is_empty() || query.len() > 200 {
        return Ok(Vec::new());
    }
    let Some((url, key, extra)) = endpoint(&engine) else {
        return Ok(Vec::new());
    };
    let mut request = client()?.get(url).query(&[(key, query)]);
    if let Some(extra) = extra {
        request = request.query(&[extra]);
    }
    let response = request.send().await.map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    let body = response.text().await.map_err(|error| error.to_string())?;
    let value: serde_json::Value =
        serde_json::from_str(&body).map_err(|error| error.to_string())?;
    Ok(value
        .get(1)
        .and_then(|list| list.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_str())
                .filter(|item| !item.eq_ignore_ascii_case(query))
                .take(8)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default())
}

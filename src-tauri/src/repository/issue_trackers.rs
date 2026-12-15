use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use base64::Engine;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredTrackerAuth {
    provider: String, // "linear" | "jira"
    access_token: String,
    refresh_token: Option<String>,
    email: Option<String>,
    site_url: Option<String>,
    cloud_id: Option<String>,
    account_name: Option<String>,
    expires_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueTrackerStatus {
    pub provider: String,
    pub connected: bool,
    pub account_name: Option<String>,
    pub site_url: Option<String>,
    pub auth_mode: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueTrackerConnectRequest {
    pub provider: String, // "linear" | "jira"
    pub action: String,   // "start_pkce" | "exchange_code" | "set_token" | "disconnect"
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub redirect_uri: Option<String>,
    pub code: Option<String>,
    pub state: Option<String>,
    pub access_token: Option<String>,
    pub email: Option<String>,
    pub site_url: Option<String>,
    pub cloud_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueTrackerConnectResponse {
    pub provider: String,
    pub connected: bool,
    pub authorize_url: Option<String>,
    pub state: Option<String>,
    pub account_name: Option<String>,
    pub site_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncedTrackerIssue {
    pub id: String,
    pub key: String,
    pub title: String,
    pub description: Option<String>,
    pub state: String,
    pub state_id: Option<String>,
    pub priority: Option<String>,
    pub assignee: Option<String>,
    pub url: String,
    pub provider: String,
    pub available_states: Vec<TrackerStateOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerStateOption {
    pub id: String,
    pub name: String,
}

struct PendingPkce {
    verifier: String,
    client_id: String,
    redirect_uri: String,
}

static PENDING_PKCE: OnceLock<Mutex<HashMap<String, PendingPkce>>> = OnceLock::new();

fn pkce_store() -> &'static Mutex<HashMap<String, PendingPkce>> {
    PENDING_PKCE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn trackers_file_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("Couldn't resolve app data directory: {err}"))?;
    Ok(dir.join("issue_trackers.json"))
}

fn load_auth_map(app: &AppHandle) -> HashMap<String, StoredTrackerAuth> {
    let Ok(path) = trackers_file_path(app) else {
        return HashMap::new();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_auth_map(
    app: &AppHandle,
    map: &HashMap<String, StoredTrackerAuth>,
) -> Result<(), String> {
    let path = trackers_file_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Couldn't create app data directory: {err}"))?;
    }
    let json = serde_json::to_string_pretty(map)
        .map_err(|err| format!("Couldn't serialize tracker credentials: {err}"))?;
    std::fs::write(&path, json).map_err(|err| format!("Couldn't save tracker credentials: {err}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn generate_pkce() -> (String, String, String) {
    let mut verifier_bytes = [0u8; 32];
    let mut state_bytes = [0u8; 16];
    let mut rng = rand::rng();
    rng.fill_bytes(&mut verifier_bytes);
    rng.fill_bytes(&mut state_bytes);
    let verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(verifier_bytes);
    let challenge_hash = Sha256::digest(verifier.as_bytes());
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(challenge_hash);
    let state = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(state_bytes);
    (verifier, challenge, state)
}

fn linear_auth_header(token: &str) -> String {
    let trimmed = token.trim();
    if trimmed.starts_with("lin_api_") || trimmed.starts_with("Bearer ") {
        trimmed.to_owned()
    } else {
        format!("Bearer {trimmed}")
    }
}

fn jira_request(
    client: &reqwest::Client,
    method: reqwest::Method,
    auth: &StoredTrackerAuth,
    path: &str,
) -> Result<reqwest::RequestBuilder, String> {
    let base = if let Some(cloud_id) = auth.cloud_id.as_deref().filter(|s| !s.is_empty()) {
        format!("https://api.atlassian.com/ex/jira/{cloud_id}/rest/api/3")
    } else if let Some(site) = auth.site_url.as_deref().filter(|s| !s.is_empty()) {
        format!("{}/rest/api/3", site.trim_end_matches('/'))
    } else {
        return Err("Jira connection requires a site URL or Atlassian cloud ID.".into());
    };
    let url = format!("{base}/{}", path.trim_start_matches('/'));
    let req = client
        .request(method, &url)
        .header(reqwest::header::ACCEPT, "application/json");
    if let Some(email) = auth.email.as_deref().filter(|s| !s.is_empty()) {
        Ok(req.basic_auth(email, Some(&auth.access_token)))
    } else {
        Ok(req.bearer_auth(&auth.access_token))
    }
}

#[tauri::command]
pub async fn repo_issue_tracker_status(app: AppHandle) -> Result<Vec<IssueTrackerStatus>, String> {
    let map = load_auth_map(&app);
    let mut statuses = Vec::new();
    for provider in ["linear", "jira"] {
        if let Some(stored) = map.get(provider) {
            statuses.push(IssueTrackerStatus {
                provider: provider.to_owned(),
                connected: !stored.access_token.is_empty(),
                account_name: stored.account_name.clone().or_else(|| stored.email.clone()),
                site_url: stored.site_url.clone(),
                auth_mode: if stored.refresh_token.is_some() {
                    "oauth".to_owned()
                } else {
                    "token".to_owned()
                },
            });
        } else {
            statuses.push(IssueTrackerStatus {
                provider: provider.to_owned(),
                connected: false,
                account_name: None,
                site_url: None,
                auth_mode: "none".to_owned(),
            });
        }
    }
    Ok(statuses)
}

#[tauri::command]
pub async fn repo_issue_tracker_connect(
    app: AppHandle,
    request: IssueTrackerConnectRequest,
) -> Result<IssueTrackerConnectResponse, String> {
    let provider = request.provider.trim().to_lowercase();
    if provider != "linear" && provider != "jira" {
        return Err(format!("Unsupported issue tracker provider: {provider}"));
    }

    match request.action.as_str() {
        "disconnect" => {
            let mut map = load_auth_map(&app);
            map.remove(&provider);
            save_auth_map(&app, &map)?;
            Ok(IssueTrackerConnectResponse {
                provider,
                connected: false,
                authorize_url: None,
                state: None,
                account_name: None,
                site_url: None,
            })
        }
        "start_pkce" => {
            let client_id = request
                .client_id
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    std::env::var(if provider == "linear" {
                        "MISTY_LINEAR_CLIENT_ID"
                    } else {
                        "MISTY_JIRA_CLIENT_ID"
                    })
                    .ok()
                })
                .ok_or_else(|| {
                    format!(
                        "OAuth client ID not configured for {provider}. Provide a client ID or connect with an API token."
                    )
                })?;
            let redirect_uri = request
                .redirect_uri
                .clone()
                .unwrap_or_else(|| format!("misty://oauth/{provider}/callback"));
            let (verifier, challenge, state) = generate_pkce();

            let authorize_url = if provider == "linear" {
                let mut url = url::Url::parse("https://linear.app/oauth/authorize")
                    .map_err(|e| e.to_string())?;
                url.query_pairs_mut()
                    .append_pair("client_id", &client_id)
                    .append_pair("redirect_uri", &redirect_uri)
                    .append_pair("response_type", "code")
                    .append_pair("scope", "read,write")
                    .append_pair("state", &state)
                    .append_pair("code_challenge", &challenge)
                    .append_pair("code_challenge_method", "S256");
                url.to_string()
            } else {
                let mut url = url::Url::parse("https://auth.atlassian.com/authorize")
                    .map_err(|e| e.to_string())?;
                url.query_pairs_mut()
                    .append_pair("audience", "api.atlassian.com")
                    .append_pair("client_id", &client_id)
                    .append_pair("redirect_uri", &redirect_uri)
                    .append_pair("response_type", "code")
                    .append_pair(
                        "scope",
                        "read:jira-work write:jira-work read:jira-user offline_access",
                    )
                    .append_pair("state", &state)
                    .append_pair("code_challenge", &challenge)
                    .append_pair("code_challenge_method", "S256")
                    .append_pair("prompt", "consent");
                url.to_string()
            };

            if let Ok(mut pending) = pkce_store().lock() {
                pending.insert(
                    state.clone(),
                    PendingPkce {
                        verifier,
                        client_id,
                        redirect_uri,
                    },
                );
            }

            Ok(IssueTrackerConnectResponse {
                provider,
                connected: false,
                authorize_url: Some(authorize_url),
                state: Some(state),
                account_name: None,
                site_url: None,
            })
        }
        "exchange_code" => {
            let code = request
                .code
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Missing OAuth authorization code.")?;
            let state = request
                .state
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Missing OAuth state.")?;

            let pkce = pkce_store()
                .lock()
                .ok()
                .and_then(|mut map| map.remove(state))
                .ok_or("OAuth PKCE session expired or unknown.")?;

            let client = reqwest::Client::new();
            let (access_token, refresh_token, cloud_id, site_url, account_name) =
                if provider == "linear" {
                    let form_body = {
                        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
                        serializer
                            .append_pair("grant_type", "authorization_code")
                            .append_pair("code", code)
                            .append_pair("redirect_uri", &pkce.redirect_uri)
                            .append_pair("client_id", &pkce.client_id)
                            .append_pair("code_verifier", &pkce.verifier);
                        if let Some(secret) = request.client_secret.filter(|s| !s.trim().is_empty()) {
                            serializer.append_pair("client_secret", &secret);
                        }
                        serializer.finish()
                    };
                    let resp = client
                        .post("https://api.linear.app/oauth/token")
                        .header(
                            reqwest::header::CONTENT_TYPE,
                            "application/x-www-form-urlencoded",
                        )
                        .body(form_body)
                        .send()
                        .await
                        .map_err(|e| format!("Linear token exchange failed: {e}"))?;
                    if !resp.status().is_success() {
                        return Err(format!("Linear token endpoint returned {}", resp.status()));
                    }
                    let json: serde_json::Value =
                        resp.json().await.map_err(|e| format!("Invalid Linear response: {e}"))?;
                    let token = json["access_token"]
                        .as_str()
                        .ok_or("Linear response missing access_token")?
                        .to_owned();
                    let refresh = json["refresh_token"].as_str().map(str::to_owned);
                    (token, refresh, None, Some("https://linear.app".to_owned()), None)
                } else {
                    let mut body = serde_json::json!({
                        "grant_type": "authorization_code",
                        "client_id": pkce.client_id,
                        "code": code,
                        "redirect_uri": pkce.redirect_uri,
                        "code_verifier": pkce.verifier,
                    });
                    if let Some(secret) = request.client_secret.filter(|s| !s.trim().is_empty()) {
                        body["client_secret"] = serde_json::Value::String(secret);
                    }
                    let resp = client
                        .post("https://auth.atlassian.com/oauth/token")
                        .json(&body)
                        .send()
                        .await
                        .map_err(|e| format!("Atlassian token exchange failed: {e}"))?;
                    if !resp.status().is_success() {
                        return Err(format!("Atlassian token endpoint returned {}", resp.status()));
                    }
                    let json: serde_json::Value = resp
                        .json()
                        .await
                        .map_err(|e| format!("Invalid Atlassian response: {e}"))?;
                    let token = json["access_token"]
                        .as_str()
                        .ok_or("Atlassian response missing access_token")?
                        .to_owned();
                    let refresh = json["refresh_token"].as_str().map(str::to_owned);

                    let resources: Vec<serde_json::Value> = match client
                        .get("https://api.atlassian.com/oauth/token/accessible-resources")
                        .bearer_auth(&token)
                        .send()
                        .await
                    {
                        Ok(r) => r.json().await.unwrap_or_default(),
                        Err(_) => Vec::new(),
                    };
                    let first = resources.first();
                    let cloud = first
                        .and_then(|r| r["id"].as_str())
                        .map(str::to_owned)
                        .or(request.cloud_id);
                    let site = first
                        .and_then(|r| r["url"].as_str())
                        .map(str::to_owned)
                        .or(request.site_url);
                    let name = first.and_then(|r| r["name"].as_str()).map(str::to_owned);
                    (token, refresh, cloud, site, name)
                };

            let mut map = load_auth_map(&app);
            map.insert(
                provider.clone(),
                StoredTrackerAuth {
                    provider: provider.clone(),
                    access_token,
                    refresh_token,
                    email: request.email,
                    site_url: site_url.clone(),
                    cloud_id,
                    account_name: account_name.clone(),
                    expires_at_ms: None,
                },
            );
            save_auth_map(&app, &map)?;

            Ok(IssueTrackerConnectResponse {
                provider,
                connected: true,
                authorize_url: None,
                state: None,
                account_name,
                site_url,
            })
        }
        "set_token" => {
            let token = request
                .access_token
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Enter an API key or access token.")?
                .to_owned();
            let site_url = request
                .site_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| (provider == "linear").then(|| "https://linear.app".to_owned()));
            let account_name = request.email.clone().or_else(|| Some(provider.clone()));

            let mut map = load_auth_map(&app);
            map.insert(
                provider.clone(),
                StoredTrackerAuth {
                    provider: provider.clone(),
                    access_token: token,
                    refresh_token: None,
                    email: request.email,
                    site_url: site_url.clone(),
                    cloud_id: request.cloud_id,
                    account_name: account_name.clone(),
                    expires_at_ms: None,
                },
            );
            save_auth_map(&app, &map)?;

            Ok(IssueTrackerConnectResponse {
                provider,
                connected: true,
                authorize_url: None,
                state: None,
                account_name,
                site_url,
            })
        }
        other => Err(format!("Unknown issue tracker action: {other}")),
    }
}

#[tauri::command]
pub async fn repo_issue_tracker_search(
    app: AppHandle,
    provider: String,
    query: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<SyncedTrackerIssue>, String> {
    let provider = provider.trim().to_lowercase();
    let map = load_auth_map(&app);
    let auth = map
        .get(&provider)
        .ok_or_else(|| format!("{provider} is not connected yet."))?;
    let cap = limit.unwrap_or(25).clamp(1, 50);
    let needle = query.unwrap_or_default().trim().to_owned();
    let client = reqwest::Client::new();

    if provider == "linear" {
        let gql = if needle.is_empty() {
            serde_json::json!({
                "query": r#"
                    query($first: Int!) {
                        issues(first: $first, orderBy: updatedAt) {
                            nodes {
                                id
                                identifier
                                title
                                description
                                url
                                priorityLabel
                                state { id name }
                                assignee { name }
                                team { states { nodes { id name } } }
                            }
                        }
                    }
                "#,
                "variables": { "first": cap }
            })
        } else {
            serde_json::json!({
                "query": r#"
                    query($term: String!, $first: Int!) {
                        issueSearch(query: $term, first: $first) {
                            nodes {
                                id
                                identifier
                                title
                                description
                                url
                                priorityLabel
                                state { id name }
                                assignee { name }
                                team { states { nodes { id name } } }
                            }
                        }
                    }
                "#,
                "variables": { "term": needle, "first": cap }
            })
        };

        let resp = client
            .post("https://api.linear.app/graphql")
            .header(
                reqwest::header::AUTHORIZATION,
                linear_auth_header(&auth.access_token),
            )
            .json(&gql)
            .send()
            .await
            .map_err(|err| format!("Linear GraphQL request failed: {err}"))?;
        if !resp.status().is_success() {
            return Err(format!("Linear API returned {}", resp.status()));
        }
        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|err| format!("Couldn't parse Linear response: {err}"))?;
        if let Some(errors) = body["errors"].as_array() {
            if let Some(msg) = errors.first().and_then(|e| e["message"].as_str()) {
                return Err(format!("Linear error: {msg}"));
            }
        }
        let nodes = body["data"]["issueSearch"]["nodes"]
            .as_array()
            .or_else(|| body["data"]["issues"]["nodes"].as_array())
            .cloned()
            .unwrap_or_default();

        return Ok(nodes
            .into_iter()
            .map(|node| {
                let available_states = node["team"]["states"]["nodes"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|st| {
                                Some(TrackerStateOption {
                                    id: st["id"].as_str()?.to_owned(),
                                    name: st["name"].as_str()?.to_owned(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                SyncedTrackerIssue {
                    id: node["id"].as_str().unwrap_or("").to_owned(),
                    key: node["identifier"].as_str().unwrap_or("").to_owned(),
                    title: node["title"].as_str().unwrap_or("").to_owned(),
                    description: node["description"].as_str().map(str::to_owned),
                    state: node["state"]["name"].as_str().unwrap_or("Open").to_owned(),
                    state_id: node["state"]["id"].as_str().map(str::to_owned),
                    priority: node["priorityLabel"].as_str().map(str::to_owned),
                    assignee: node["assignee"]["name"].as_str().map(str::to_owned),
                    url: node["url"].as_str().unwrap_or("").to_owned(),
                    provider: "linear".to_owned(),
                    available_states,
                }
            })
            .collect());
    }

    if provider == "jira" {
        let jql = if needle.is_empty() {
            "ORDER BY updated DESC".to_owned()
        } else {
            let escaped = needle.replace('"', "\\\"");
            format!("summary ~ \"{escaped}\" OR key = \"{escaped}\" ORDER BY updated DESC")
        };
        let req = jira_request(&client, reqwest::Method::GET, auth, "search/jql")?.query(&[
            ("jql", jql.as_str()),
            ("maxResults", &cap.to_string()),
            ("fields", "summary,status,priority,assignee,description"),
        ]);
        let resp = req
            .send()
            .await
            .map_err(|err| format!("Jira search failed: {err}"))?;
        if !resp.status().is_success() {
            return Err(format!("Jira API returned {}", resp.status()));
        }
        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|err| format!("Couldn't parse Jira response: {err}"))?;
        let site = auth.site_url.as_deref().unwrap_or("").trim_end_matches('/');
        let issues = body["issues"].as_array().cloned().unwrap_or_default();
        return Ok(issues
            .into_iter()
            .map(|item| {
                let key = item["key"].as_str().unwrap_or("").to_owned();
                let url = if !site.is_empty() && !key.is_empty() {
                    format!("{site}/browse/{key}")
                } else {
                    String::new()
                };
                SyncedTrackerIssue {
                    id: item["id"].as_str().unwrap_or(&key).to_owned(),
                    key,
                    title: item["fields"]["summary"].as_str().unwrap_or("").to_owned(),
                    description: item["fields"]["description"].as_str().map(str::to_owned),
                    state: item["fields"]["status"]["name"]
                        .as_str()
                        .unwrap_or("Open")
                        .to_owned(),
                    state_id: item["fields"]["status"]["id"].as_str().map(str::to_owned),
                    priority: item["fields"]["priority"]["name"].as_str().map(str::to_owned),
                    assignee: item["fields"]["assignee"]["displayName"]
                        .as_str()
                        .map(str::to_owned),
                    url,
                    provider: "jira".to_owned(),
                    available_states: Vec::new(),
                }
            })
            .collect());
    }

    Err(format!("Unsupported issue tracker provider: {provider}"))
}

#[tauri::command]
pub async fn repo_issue_tracker_transition(
    app: AppHandle,
    provider: String,
    issue_id: String,
    state_id_or_name: String,
) -> Result<SyncedTrackerIssue, String> {
    let provider = provider.trim().to_lowercase();
    let map = load_auth_map(&app);
    let auth = map
        .get(&provider)
        .ok_or_else(|| format!("{provider} is not connected yet."))?;
    let client = reqwest::Client::new();

    if provider == "linear" {
        let gql = serde_json::json!({
            "query": r#"
                mutation($id: String!, $stateId: String!) {
                    issueUpdate(id: $id, input: { stateId: $stateId }) {
                        success
                        issue {
                            id
                            identifier
                            title
                            url
                            state { id name }
                            assignee { name }
                            priorityLabel
                        }
                    }
                }
            "#,
            "variables": {
                "id": issue_id,
                "stateId": state_id_or_name
            }
        });
        let resp = client
            .post("https://api.linear.app/graphql")
            .header(
                reqwest::header::AUTHORIZATION,
                linear_auth_header(&auth.access_token),
            )
            .json(&gql)
            .send()
            .await
            .map_err(|err| format!("Linear transition failed: {err}"))?;
        if !resp.status().is_success() {
            return Err(format!("Linear API returned {}", resp.status()));
        }
        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|err| format!("Couldn't parse Linear transition response: {err}"))?;
        let issue = &body["data"]["issueUpdate"]["issue"];
        return Ok(SyncedTrackerIssue {
            id: issue["id"].as_str().unwrap_or(&issue_id).to_owned(),
            key: issue["identifier"].as_str().unwrap_or("").to_owned(),
            title: issue["title"].as_str().unwrap_or("").to_owned(),
            description: None,
            state: issue["state"]["name"]
                .as_str()
                .unwrap_or(&state_id_or_name)
                .to_owned(),
            state_id: issue["state"]["id"].as_str().map(str::to_owned),
            priority: issue["priorityLabel"].as_str().map(str::to_owned),
            assignee: issue["assignee"]["name"].as_str().map(str::to_owned),
            url: issue["url"].as_str().unwrap_or("").to_owned(),
            provider: "linear".to_owned(),
            available_states: Vec::new(),
        });
    }

    if provider == "jira" {
        let transitions_path = format!("issue/{issue_id}/transitions");
        let list_resp = jira_request(&client, reqwest::Method::GET, auth, &transitions_path)?
            .send()
            .await
            .map_err(|err| format!("Couldn't list Jira transitions: {err}"))?;
        let list_json: serde_json::Value = list_resp
            .json()
            .await
            .unwrap_or_else(|_| serde_json::json!({}));
        let transition_id = list_json["transitions"]
            .as_array()
            .and_then(|arr| {
                arr.iter().find(|t| {
                    t["id"].as_str() == Some(state_id_or_name.as_str())
                        || t["name"]
                            .as_str()
                            .is_some_and(|n| n.eq_ignore_ascii_case(&state_id_or_name))
                })
            })
            .and_then(|t| t["id"].as_str())
            .unwrap_or(&state_id_or_name)
            .to_owned();

        let post_resp = jira_request(&client, reqwest::Method::POST, auth, &transitions_path)?
            .json(&serde_json::json!({ "transition": { "id": transition_id } }))
            .send()
            .await
            .map_err(|err| format!("Jira transition failed: {err}"))?;
        if !post_resp.status().is_success() {
            return Err(format!("Jira transition returned {}", post_resp.status()));
        }
        let site = auth.site_url.as_deref().unwrap_or("").trim_end_matches('/');
        return Ok(SyncedTrackerIssue {
            id: issue_id.clone(),
            key: issue_id.clone(),
            title: String::new(),
            description: None,
            state: state_id_or_name,
            state_id: Some(transition_id),
            priority: None,
            assignee: None,
            url: if !site.is_empty() {
                format!("{site}/browse/{issue_id}")
            } else {
                String::new()
            },
            provider: "jira".to_owned(),
            available_states: Vec::new(),
        });
    }

    Err(format!("Unsupported issue tracker provider: {provider}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_pkce_challenge() {
        let (verifier, challenge, state) = generate_pkce();
        assert!(!verifier.is_empty());
        assert!(!challenge.is_empty());
        assert!(!state.is_empty());
        assert_ne!(verifier, challenge);
    }
}

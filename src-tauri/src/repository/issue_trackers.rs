use std::collections::HashMap;
pub(crate) mod changes;
mod provider;
mod vault;
use std::sync::{Mutex, OnceLock};
use vault::Owner;

use base64::Engine;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredTrackerAuth {
    connection_id: String,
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
    pub connection_id: Option<String>,
    pub provider: String,
    pub connected: bool,
    pub account_name: Option<String>,
    pub site_url: Option<String>,
    pub auth_mode: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueTrackerConnectRequest {
    pub connection_id: Option<String>,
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
    owner: Owner,
    provider: String,
    created: std::time::Instant,
    verifier: String,
    client_id: String,
    redirect_uri: String,
}

static PENDING_PKCE: OnceLock<Mutex<HashMap<String, PendingPkce>>> = OnceLock::new();

fn pkce_store() -> &'static Mutex<HashMap<String, PendingPkce>> {
    PENDING_PKCE.get_or_init(|| Mutex::new(HashMap::new()))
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
        if !provider::atom(cloud_id) {
            return Err("Invalid Jira Cloud ID.".into());
        }
        format!("https://api.atlassian.com/ex/jira/{cloud_id}/rest/api/3")
    } else if let Some(site) = auth.site_url.as_deref().filter(|s| !s.is_empty()) {
        format!("{}/rest/api/3", provider::jira_site(site)?)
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
pub async fn repo_issue_tracker_status<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    scope: String,
) -> Result<Vec<IssueTrackerStatus>, String> {
    let owner = Owner::checked(&webview, &scope)?;
    let mut statuses = Vec::new();
    for provider in ["linear", "jira"] {
        let auth = owner.read(provider).await?;
        statuses.push(IssueTrackerStatus {
            provider: provider.into(),
            connected: auth.is_some(),
            connection_id: auth.as_ref().map(|a| a.connection_id.clone()),
            account_name: auth.as_ref().and_then(|a| a.account_name.clone()),
            site_url: auth.as_ref().and_then(|a| a.site_url.clone()),
            auth_mode: match auth {
                Some(a) if a.refresh_token.is_some() => "oauth",
                Some(_) => "token",
                None => "none",
            }
            .into(),
        });
    }
    owner.check()?;
    Ok(statuses)
}

#[tauri::command]
pub async fn repo_issue_tracker_connect<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    scope: String,
    request: IssueTrackerConnectRequest,
) -> Result<IssueTrackerConnectResponse, String> {
    let owner = Owner::checked(&webview, &scope)?;
    let provider = request.provider.trim().to_lowercase();
    if provider != "linear" && provider != "jira" {
        return Err("Unsupported issue tracker.".into());
    }

    if request.action != "disconnect" && owner.read(&provider).await?.is_some() {
        return Err(vault::STALE.into());
    }
    match request.action.as_str() {
        "disconnect" => {
            owner.disconnect(&provider, request.connection_id).await?;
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
            if redirect_uri != format!("misty://oauth/{provider}/callback")
                || client_id.len() > 256
                || client_id.chars().any(char::is_control)
            {
                return Err("Invalid OAuth settings.".into());
            }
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

            {
                let mut pending = pkce_store()
                    .lock()
                    .map_err(|_| "OAuth session unavailable.")?;
                pending.retain(|_, entry| {
                    entry.created.elapsed().as_secs() < 600
                        && (entry.owner != owner || entry.provider != provider)
                });
                pending.insert(
                    state.clone(),
                    PendingPkce {
                        owner,
                        provider: provider.clone(),
                        created: std::time::Instant::now(),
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
                .and_then(|mut map| {
                    let entry = map.get(state)?;
                    if entry.provider != provider
                        || entry.owner != owner
                        || entry.created.elapsed().as_secs() >= 600
                    {
                        return None;
                    }
                    map.remove(state)
                })
                .ok_or("OAuth PKCE session expired or unknown.")?;

            let client = provider::client()?;
            let (access_token, refresh_token, cloud_id, site_url, account_name) = if provider
                == "linear"
            {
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
                let json = provider::read(
                    client
                        .post("https://api.linear.app/oauth/token")
                        .header(
                            reqwest::header::CONTENT_TYPE,
                            "application/x-www-form-urlencoded",
                        )
                        .body(form_body),
                )
                .await?;
                let token = json["access_token"]
                    .as_str()
                    .ok_or("Linear response missing access_token")?
                    .to_owned();
                let refresh = json["refresh_token"].as_str().map(str::to_owned);
                (
                    token,
                    refresh,
                    None,
                    Some("https://linear.app".to_owned()),
                    None,
                )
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
                let json = provider::read(
                    client
                        .post("https://auth.atlassian.com/oauth/token")
                        .json(&body),
                )
                .await?;
                let token = json["access_token"]
                    .as_str()
                    .ok_or("Atlassian response missing access_token")?
                    .to_owned();
                let refresh = json["refresh_token"].as_str().map(str::to_owned);

                owner.check()?;
                let resources = provider::read(
                    client
                        .get("https://api.atlassian.com/oauth/token/accessible-resources")
                        .bearer_auth(&token),
                )
                .await?;
                let list = resources
                    .as_array()
                    .ok_or("No accessible Jira Cloud sites.")?;
                let site = list
                    .iter()
                    .find(|r| match request.cloud_id.as_deref() {
                        Some(id) => r["id"].as_str() == Some(id),
                        None => list.len() == 1,
                    })
                    .ok_or("Select one accessible Jira Cloud site.")?;
                let cloud = site["id"]
                    .as_str()
                    .filter(|s| provider::atom(s))
                    .ok_or("Invalid Jira Cloud site.")?
                    .to_owned();
                let url = provider::jira_site(site["url"].as_str().unwrap_or_default())?;
                (token, refresh, Some(cloud), Some(url), None)
            };

            let mut auth = StoredTrackerAuth {
                connection_id: generate_pkce().2,
                provider: provider.clone(),
                access_token,
                refresh_token,
                email: None,
                site_url: site_url.clone(),
                cloud_id,
                account_name,
                expires_at_ms: None,
            };
            owner.check()?;
            let account_name = Some(provider::verify(&auth).await?);
            auth.account_name = account_name.clone();
            owner.connect(auth).await?;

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
            if token.len() > 8192 || token.chars().any(char::is_control) {
                return Err("Invalid API token.".into());
            }
            let (site_url, email, cloud_id) = if provider == "jira" {
                let site = provider::jira_site(request.site_url.as_deref().unwrap_or_default())?;
                match request
                    .email
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(email) => {
                        if email.len() > 254
                            || !email.contains('@')
                            || email.contains(':')
                            || email.chars().any(char::is_whitespace)
                        {
                            return Err("Enter your Jira account email.".into());
                        }
                        (Some(site), Some(email.to_owned()), None)
                    }
                    None => {
                        // Orca's Jira gateway lookup is intentionally anonymous. A scoped
                        // API token is sent only to Atlassian's fixed HTTPS gateway.
                        owner.check()?;
                        let tenant = provider::read(
                            provider::client()?.get(format!("{site}/_edge/tenant_info")),
                        )
                        .await?;
                        let cloud = tenant["cloudId"]
                            .as_str()
                            .filter(|id| provider::atom(id))
                            .ok_or("Couldn't identify that Jira Cloud site.")?;
                        (Some(site), None, Some(cloud.to_owned()))
                    }
                }
            } else {
                (Some("https://linear.app".into()), None, None)
            };
            let mut auth = StoredTrackerAuth {
                connection_id: generate_pkce().2,
                provider: provider.clone(),
                access_token: token,
                refresh_token: None,
                email,
                site_url: site_url.clone(),
                cloud_id,
                account_name: None,
                expires_at_ms: None,
            };
            owner.check()?;
            let account_name = Some(provider::verify(&auth).await?);
            auth.account_name = account_name.clone();
            owner.connect(auth).await?;
            Ok(IssueTrackerConnectResponse {
                provider,
                connected: true,
                authorize_url: None,
                state: None,
                account_name,
                site_url,
            })
        }
        _ => Err("Unknown issue tracker action.".into()),
    }
}

#[tauri::command]
pub async fn repo_issue_tracker_search<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    scope: String,
    connection_id: String,
    provider: String,
    query: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<SyncedTrackerIssue>, String> {
    let owner = Owner::checked(&webview, &scope)?;
    let auth = owner.require(&provider, &connection_id).await?;
    let result = search(&auth, query, limit).await?;
    owner.require(&provider, &connection_id).await?;
    Ok(result)
}

async fn search(
    auth: &StoredTrackerAuth,
    query: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<SyncedTrackerIssue>, String> {
    let provider = &auth.provider;
    let cap = limit.unwrap_or(25).clamp(1, 50);
    let needle = query.unwrap_or_default().trim().to_owned();
    if needle.len() > 512 || needle.chars().any(char::is_control) {
        return Err("Enter a shorter issue search.".into());
    }
    let client = provider::client()?;

    if provider == "linear" {
        // Port of Orca SEARCH_ISSUES_QUERY and the exact issue path. Variable
        // binding avoids treating issue titles and pasted keys as GraphQL.
        let fields="id identifier title description url priority state { id name } assignee { displayName } team { states { nodes { id name } } }";
        let gql = if provider::key(&needle) {
            serde_json::json!({"query":format!("query($id: String!) {{ issue(id:$id) {{ {fields} }} }}"),"variables":{"id":needle.to_ascii_uppercase()}})
        } else if needle.is_empty() {
            serde_json::json!({"query":format!("query($first: Int!) {{ issues(first:$first, orderBy:updatedAt) {{ nodes {{ {fields} }} }} }}"),"variables":{"first":cap}})
        } else {
            serde_json::json!({"query":format!("query($term: String!, $first: Int!) {{ searchIssues(term: $term, first: $first) {{ nodes {{ {fields} }} }} }}"),"variables":{"term":needle,"first":cap}})
        };
        let body = provider::read(
            client
                .post("https://api.linear.app/graphql")
                .header(
                    reqwest::header::AUTHORIZATION,
                    linear_auth_header(&auth.access_token),
                )
                .json(&gql),
        )
        .await?;
        let nodes = if provider::key(&needle) {
            body["data"]["issue"]
                .as_object()
                .map(|_| vec![body["data"]["issue"].clone()])
                .unwrap_or_default()
        } else {
            body["data"][if needle.is_empty() {
                "issues"
            } else {
                "searchIssues"
            }]["nodes"]
                .as_array()
                .ok_or("Couldn't read Linear issues.")?
                .clone()
        };
        return Ok(nodes
            .into_iter()
            .take(cap as usize)
            .filter(|node| node["identifier"].as_str().is_some_and(provider::key))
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
                    priority: node["priority"]
                        .as_u64()
                        .and_then(|n| {
                            ["No priority", "Urgent", "High", "Medium", "Low"].get(n as usize)
                        })
                        .map(|s| s.to_string()),
                    assignee: node["assignee"]["displayName"].as_str().map(str::to_owned),
                    url: node["url"].as_str().unwrap_or("").to_owned(),
                    provider: "linear".to_owned(),
                    available_states,
                }
            })
            .collect());
    }

    if provider == "jira" {
        let body=provider::read(jira_request(&client,reqwest::Method::POST,auth,"search/jql")?
            .json(&serde_json::json!({"jql":provider::jql(&needle),"maxResults":cap,"fields":["summary","status","priority","assignee","description"]}))).await?;
        let site = provider::jira_site(auth.site_url.as_deref().unwrap_or_default())?;
        let issues = body["issues"]
            .as_array()
            .ok_or("Couldn't read Jira issues.")?;
        return Ok(issues
            .iter()
            .take(cap as usize)
            .filter(|item| item["key"].as_str().is_some_and(provider::key))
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
                    description: provider::description(&item["fields"]["description"]),
                    state: item["fields"]["status"]["name"]
                        .as_str()
                        .unwrap_or("Open")
                        .to_owned(),
                    state_id: item["fields"]["status"]["id"].as_str().map(str::to_owned),
                    priority: item["fields"]["priority"]["name"]
                        .as_str()
                        .map(str::to_owned),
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
pub async fn repo_issue_tracker_transition<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    scope: String,
    connection_id: String,
    provider: String,
    issue_id: String,
    state_id_or_name: String,
) -> Result<SyncedTrackerIssue, String> {
    let owner = Owner::checked(&webview, &scope)?;
    let auth = &owner.require(&provider, &connection_id).await?;
    if !(provider::atom(&issue_id) || provider::key(&issue_id))
        || state_id_or_name.trim().is_empty()
        || state_id_or_name.len() > 128
    {
        return Err("Invalid tracker issue or state.".into());
    }
    let client = provider::client()?;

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
        let body = provider::read(
            client
                .post("https://api.linear.app/graphql")
                .header(
                    reqwest::header::AUTHORIZATION,
                    linear_auth_header(&auth.access_token),
                )
                .json(&gql),
        )
        .await?;
        owner.require(&provider, &connection_id).await?;
        if body["data"]["issueUpdate"]["success"] != true {
            return Err("Linear didn't confirm the update.".into());
        }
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
        let list_json = provider::read(jira_request(
            &client,
            reqwest::Method::GET,
            auth,
            &transitions_path,
        )?)
        .await?;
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
            .ok_or("That Jira transition is not currently available.")?
            .to_owned();
        owner.require(&provider, &connection_id).await?;
        let post_resp = jira_request(&client, reqwest::Method::POST, auth, &transitions_path)?
            .json(&serde_json::json!({ "transition": { "id": transition_id } }))
            .send()
            .await
            .map_err(|_| provider::NETWORK)?;
        owner.require(&provider, &connection_id).await?;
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
mod tests;

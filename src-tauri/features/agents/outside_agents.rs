//! Agents outside Misty (Claude Code, Codex or Cursor run by the person in a terminal or an
//! editor) reach Misty's file tools through an MCP endpoint of their own on 127.0.0.1, apart from
//! the one Misty's own engines use. Each is a named connection the person makes in Settings; its
//! token is shown once and only its SHA-256 is kept, so nothing secret is stored. An outside agent
//! gets the `files.*` tools alone, never a Space's chat, the browser, apps or the account, and
//! reaches nothing until the person lends it folders: every call passes the same check and audit
//! as Misty's own agents (`files/agent_authorize.rs`), under the agent id `outside-<id>`.
use std::sync::{Arc, LazyLock};

use axum::{
    extract::{Request, State as AxumState},
    http::{header, request::Parts, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
    Router,
};
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Extensions,
        Implementation, InitializeRequestParams, InitializeResult, ListToolsResult,
        PaginatedRequestParams, ResultType, ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
    transport::streamable_http_server::{
        session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
    },
    ErrorData, RoleServer, ServerHandler,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, Webview};
use tokio::sync::OnceCell;

use crate::app::runtime::MistyRuntime;

const CATALOG: &str = include_str!("runs/local_prompt/catalog.json");
const SCOPE: &str = "agents:outside";
const USUAL_PORT: u16 = 47610;
const PREFIX: &str = "outside-";
const LEFT_OUT: [&str; 2] = ["files.delete", "files.reveal"];
const INSTRUCTIONS: &str = "Misty's files_* tools reach the folders the person lent you in Misty, \
by full path, and nothing else. They never reach Misty's data, keys or other secrets, and never \
change AGENTS.md, CLAUDE.md, SKILL.md or CI workflows. Find with files_glob, files_grep and \
files_search_content; read a part of a file with files_read. To change a file that exists, call \
files_stat and pass its contentHash as files_write's expect: a stale write is refused. Nothing is \
overwritten: Misty keeps the earlier version of what a change replaces. Never delete: move what \
should go with files_trash, where the person looks it over.";

static PORT: OnceCell<u16> = OnceCell::const_new();

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Connection {
    id: String,
    name: String,
    hash: String,
    created_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutsideAgent {
    id: String,
    agent_id: String,
    name: String,
    created_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MadeConnection {
    agent: OutsideAgent,
    token: String,
    url: String,
    config: String,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn hash_of(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn store(app: &AppHandle) -> database::store::Store {
    app.state::<MistyRuntime>().environment.store()
}

fn read(app: &AppHandle) -> Vec<Connection> {
    let Ok(connection) = store(app).connect() else {
        return Vec::new();
    };
    let text: Option<String> = connection
        .query_row(
            "SELECT document FROM settings_state WHERE scope = ?1",
            [SCOPE],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    text.and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write(app: &AppHandle, all: &[Connection]) -> Result<(), String> {
    let connection = store(app)
        .connect()
        .map_err(|_| "Misty couldn't read its settings.".to_string())?;
    let document = serde_json::to_string(all).map_err(|error| error.to_string())?;
    connection
        .execute(
            "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
             ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
            params![SCOPE, document],
        )
        .map(|_| ())
        .map_err(|_| "Misty couldn't save its settings.".to_string())
}

fn view(connection: &Connection) -> OutsideAgent {
    OutsideAgent {
        id: connection.id.clone(),
        agent_id: format!("{PREFIX}{}", connection.id),
        name: connection.name.clone(),
        created_at: connection.created_at,
    }
}

pub(crate) fn is_outside(agent_id: &str) -> bool {
    agent_id.starts_with(PREFIX)
}

fn wire_name(name: &str) -> String {
    name.replace('.', "_")
}

fn offered(name: &str) -> bool {
    name.starts_with("files.") && !LEFT_OUT.contains(&name)
}

fn tools() -> &'static Vec<Value> {
    static TOOLS: LazyLock<Vec<Value>> = LazyLock::new(|| {
        let catalog: Vec<Value> = serde_json::from_str(CATALOG).unwrap_or_default();
        catalog
            .iter()
            .filter(|tool| tool["name"].as_str().is_some_and(offered))
            .map(|tool| {
                json!({
                    "name": wire_name(tool["name"].as_str().unwrap_or("")),
                    "description": tool["description"],
                    "inputSchema": if tool["inputSchema"].is_object() {
                        tool["inputSchema"].clone()
                    } else {
                        json!({ "type": "object" })
                    },
                    "annotations": tool["annotations"],
                })
            })
            .collect()
    });
    &TOOLS
}

fn internal_name(wire: &str) -> Option<String> {
    let catalog: Vec<Value> = serde_json::from_str(CATALOG).unwrap_or_default();
    catalog.iter().find_map(|tool| {
        let name = tool["name"].as_str()?;
        (offered(name) && wire_name(name) == wire).then(|| name.to_owned())
    })
}

fn token_of(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

fn caller_of(app: &AppHandle, headers: &HeaderMap) -> Option<Connection> {
    let hash = hash_of(token_of(headers)?);
    read(app)
        .into_iter()
        .find(|connection| connection.hash == hash)
}

fn caller_in(app: &AppHandle, extensions: &Extensions) -> Option<Connection> {
    caller_of(app, &extensions.get::<Parts>()?.headers)
}

fn unknown() -> ErrorData {
    ErrorData::invalid_request("Misty doesn't know this connection.", None)
}

fn result(value: Value, error: bool) -> CallToolResult {
    let text = match value {
        Value::String(text) => text,
        other => other.to_string(),
    };
    let mut result = if error {
        CallToolResult::error(vec![ContentBlock::text(text)])
    } else {
        CallToolResult::success(vec![ContentBlock::text(text)])
    };
    if result.result_type.is_none() {
        result.result_type = Some(ResultType::COMPLETE);
    }
    result
}

struct OutsideServer {
    app: AppHandle,
}

impl ServerHandler for OutsideServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(
            Implementation::new("misty-files", env!("CARGO_PKG_VERSION")),
        )
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        caller_in(&self.app, &context.extensions).ok_or_else(unknown)?;
        context.peer.set_peer_info(request.clone());
        Ok(self
            .negotiate_initialize(&request)?
            .with_instructions(INSTRUCTIONS.to_owned()))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        caller_in(&self.app, &context.extensions).ok_or_else(unknown)?;
        let listed = if crate::files::agent_paths::tools::disk_on() {
            tools()
                .iter()
                .filter_map(|tool| serde_json::from_value::<Tool>(tool.clone()).ok())
                .collect()
        } else {
            Vec::new()
        };
        Ok(ListToolsResult::with_all_items(listed))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let caller = caller_in(&self.app, &context.extensions).ok_or_else(unknown)?;
        let Some(name) = internal_name(&request.name) else {
            return Ok(result(json!("Misty has no such tool here."), true).into());
        };
        let input = request.arguments.map(Value::Object).unwrap_or(json!({}));
        let agent = format!("{PREFIX}{}", caller.id);
        let called =
            crate::files::agent_paths::tools::call(&self.app, "", &agent, "", &name, input);
        let answered = tokio::select! {
            answered = called => answered,
            _ = context.ct.cancelled() => return Ok(result(json!("The call was cancelled."), true).into()),
        };
        Ok(match answered {
            Ok(value) => result(value, false),
            Err(refused) => result(json!(refused.message), true),
        }
        .into())
    }
}

async fn serve(
    AxumState((app, service)): AxumState<(
        AppHandle,
        StreamableHttpService<OutsideServer, LocalSessionManager>,
    )>,
    request: Request,
) -> Response {
    if caller_of(&app, request.headers()).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    service.handle(request).await.into_response()
}

async fn port(app: &AppHandle) -> Option<u16> {
    let app = app.clone();
    PORT.get_or_try_init(|| async move {
        let listener = match tokio::net::TcpListener::bind(("127.0.0.1", USUAL_PORT)).await {
            Ok(listener) => listener,
            Err(_) => tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .map_err(|error| error.to_string())?,
        };
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        let mut sessions = LocalSessionManager::default();
        sessions.session_config.keep_alive = None;
        let made = app.clone();
        let service = StreamableHttpService::new(
            move || Ok(OutsideServer { app: made.clone() }),
            Arc::new(sessions),
            StreamableHttpServerConfig::default(),
        );
        let router = Router::new()
            .route("/mcp", any(serve))
            .with_state((app, service));
        tauri::async_runtime::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Ok::<u16, String>(port)
    })
    .await
    .ok()
    .copied()
}

async fn address(app: &AppHandle) -> Option<String> {
    port(app)
        .await
        .map(|port| format!("http://127.0.0.1:{port}/mcp"))
}

pub fn start(app: &AppHandle) {
    if read(app).is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = port(&app).await;
    });
}

fn person(webview: &Webview) -> Result<(), String> {
    crate::project::person_window(webview)
}

#[tauri::command]
pub async fn outside_agents_list(
    app: AppHandle,
    webview: Webview,
) -> Result<(Vec<OutsideAgent>, Option<String>), String> {
    person(&webview)?;
    let all: Vec<OutsideAgent> = read(&app).iter().map(view).collect();
    let url = if all.is_empty() {
        None
    } else {
        address(&app).await
    };
    Ok((all, url))
}

#[tauri::command]
pub async fn outside_agents_create(
    app: AppHandle,
    webview: Webview,
    name: String,
) -> Result<MadeConnection, String> {
    person(&webview)?;
    let name = name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("A connection's name is 1 to 60 characters.".into());
    }
    let token = format!(
        "misty_{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let made = Connection {
        id: uuid::Uuid::new_v4().simple().to_string()[..12].to_owned(),
        name,
        hash: hash_of(&token),
        created_at: now_ms(),
    };
    let mut all = read(&app);
    all.push(made.clone());
    write(&app, &all)?;
    let url = address(&app)
        .await
        .ok_or_else(|| "Misty couldn't open the address for outside agents.".to_string())?;
    let config = serde_json::to_string_pretty(&json!({
        "mcpServers": {
            "misty-files": {
                "type": "http",
                "url": url,
                "headers": { "Authorization": format!("Bearer {token}") },
            },
        },
    }))
    .map_err(|error| error.to_string())?;
    Ok(MadeConnection {
        agent: view(&made),
        token,
        url,
        config,
    })
}

#[tauri::command]
pub async fn outside_agents_remove(
    app: AppHandle,
    webview: Webview,
    id: String,
) -> Result<(), String> {
    person(&webview)?;
    let mut all = read(&app);
    all.retain(|connection| connection.id != id);
    write(&app, &all)?;
    let agent = format!("{PREFIX}{id}");
    for grant in super::file_grants::listed(&app, Some(&agent), false)? {
        super::file_grants::revoke(&app, &grant.id)?;
    }
    Ok(())
}

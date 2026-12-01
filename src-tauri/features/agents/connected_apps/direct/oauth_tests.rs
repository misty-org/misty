use std::sync::{Arc, Mutex};

use axum::http::{header as h, StatusCode as Status};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Router;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

type Seen = Arc<Mutex<Vec<String>>>;

async fn listen() -> (tokio::net::TcpListener, String) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    (listener, base)
}

fn serve(listener: tokio::net::TcpListener, router: Router) {
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
}

fn json_body(value: Value) -> impl IntoResponse {
    ([(h::CONTENT_TYPE, "application/json")], value.to_string())
}

fn client() -> Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder().no_proxy().build().unwrap()
}

fn form(body: &str) -> Vec<(String, String)> {
    url::form_urlencoded::parse(body.as_bytes())
        .into_owned()
        .collect()
}

fn field(body: &str, name: &str) -> Option<String> {
    form(body)
        .into_iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

fn authorization_server(base: &str, registration: bool, methods: Value) -> Value {
    let mut found = json!({
        "authorization_endpoint": format!("{base}/authorize"),
        "token_endpoint": format!("{base}/token"),
        "code_challenge_methods_supported": methods,
    });
    if registration {
        found["registration_endpoint"] = json!(format!("{base}/register"));
    }
    found
}

async fn locked_server(challenge: String, metadata: Value, server: Value) -> String {
    let (listener, base) = listen().await;
    let challenge = challenge.replace("{base}", &base);
    let metadata =
        serde_json::from_str::<Value>(&metadata.to_string().replace("{base}", &base)).unwrap();
    let server =
        serde_json::from_str::<Value>(&server.to_string().replace("{base}", &base)).unwrap();
    let router = Router::new()
        .route(
            "/mcp",
            post(move || {
                let challenge = challenge.clone();
                async move { (Status::UNAUTHORIZED, [(h::WWW_AUTHENTICATE, challenge)], "") }
            }),
        )
        .route(
            "/meta",
            get({
                let metadata = metadata.clone();
                move || async move { json_body(metadata) }
            }),
        )
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(move || async move { json_body(metadata) }),
        )
        .route(
            "/.well-known/oauth-authorization-server",
            get(move || async move { json_body(server) }),
        );
    serve(listener, router);
    format!("{base}/mcp")
}

#[test]
fn each_access_has_its_code() {
    assert_eq!(Access::Open.code(), "open");
    assert_eq!(Access::NeedsApp.code(), "needs_app");
    assert_eq!(Access::Unreachable.code(), "unreachable");
    let found = Discovered {
        resource: String::new(),
        authorization_endpoint: String::new(),
        token_endpoint: String::new(),
        registration_endpoint: String::new(),
        scope: None,
    };
    assert_eq!(Access::Keyless(found).code(), "keyless");
}

#[test]
fn the_first_message_asks_for_app_views() {
    let body = initialize_body();
    assert_eq!(body["method"], "initialize");
    assert_eq!(body["params"]["clientInfo"]["name"], "Misty");
    assert_eq!(
        body["params"]["capabilities"]["extensions"]["io.modelcontextprotocol/ui"]["mimeTypes"][0],
        super::super::views::MIME_TYPE
    );
}

#[test]
fn an_origin_keeps_its_port_only_when_it_has_one() {
    let parse = |text: &str| url::Url::parse(text).unwrap();
    assert_eq!(
        origin(&parse("https://a.example/mcp/x")),
        "https://a.example"
    );
    assert_eq!(
        origin(&parse("http://127.0.0.1:8080/mcp")),
        "http://127.0.0.1:8080"
    );
    assert_eq!(
        origin(&parse("https://a.example:443/")),
        "https://a.example"
    );
}

#[test]
fn a_challenge_field_is_read_between_its_quotes() {
    let challenge = r#"Bearer resource_metadata="https://a/meta", scope="read write""#;
    assert_eq!(
        challenge_field(challenge, "resource_metadata").as_deref(),
        Some("https://a/meta")
    );
    assert_eq!(
        challenge_field(challenge, "scope").as_deref(),
        Some("read write")
    );
    assert!(challenge_field(challenge, "realm").is_none());
    assert!(challenge_field(r#"Bearer scope="open"#, "scope").is_none());
}

#[test]
fn a_failure_prefers_the_description_then_the_code() {
    assert_eq!(
        failure(
            &json!({ "error": "invalid_grant", "error_description": "Expired" }),
            "x"
        ),
        "Expired"
    );
    assert_eq!(
        failure(&json!({ "error": "invalid_grant" }), "x"),
        "invalid_grant"
    );
    assert_eq!(failure(&Value::Null, "fallback"), "fallback");
}

#[test]
fn random_texts_differ_and_are_url_safe() {
    let (a, b) = (random_text(), random_text());
    assert_ne!(a, b);
    assert_eq!(a.len(), 43);
    assert!(a
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
}

#[test]
fn a_finished_sign_in_with_no_page_shows_misty_s_own() {
    let done = callback_answer(true, None);
    assert!(done.starts_with("HTTP/1.1 200 OK"));
    assert!(done.contains("You're signed in"));
    assert!(done.contains(&format!("Content-Length: {}", DONE_PAGE.len())));
    let failed = callback_answer(false, Some("https://app/done"));
    assert!(failed.contains("didn't finish"));
    assert!(!failed.contains("Location"));
}

#[test]
fn a_callback_without_a_code_or_on_another_path_is_told_apart() {
    assert!(callback_code("GET /favicon.ico HTTP/1.1", "s").is_none());
    assert!(callback_code("", "s").is_none());
    assert_eq!(
        callback_code("GET /callback?state=s&error=server_error HTTP/1.1", "s"),
        Some(Err("The app didn't finish the sign-in.".to_owned()))
    );
    assert_eq!(
        callback_code("GET /callback?state=s&error=access_denied HTTP/1.1", "s"),
        Some(Err("The sign-in was cancelled.".to_owned()))
    );
}

#[tokio::test]
async fn an_address_that_is_not_one_is_unreachable() {
    assert_eq!(discover(&client(), "not a url").await, Access::Unreachable);
}

#[tokio::test]
async fn a_server_that_answers_without_sign_in_is_open() {
    let (listener, base) = listen().await;
    serve(
        listener,
        Router::new().route("/mcp", post(|| async { "{}" })),
    );
    assert_eq!(
        discover(&client(), &format!("{base}/mcp")).await,
        Access::Open
    );
}

#[tokio::test]
async fn a_server_that_fails_otherwise_is_unreachable() {
    let (listener, base) = listen().await;
    serve(
        listener,
        Router::new().route(
            "/mcp",
            post(|| async { (Status::INTERNAL_SERVER_ERROR, "") }),
        ),
    );
    assert_eq!(
        discover(&client(), &format!("{base}/mcp")).await,
        Access::Unreachable
    );
}

#[tokio::test]
async fn a_server_naming_its_metadata_signs_in_without_a_key() {
    let server = locked_server(
        r#"Bearer resource_metadata="{base}/meta""#.to_owned(),
        json!({ "resource": "{base}/mcp", "authorization_servers": ["{base}/"], "scopes_supported": ["read", "write"] }),
        authorization_server("{base}", true, json!(["plain", "S256"])),
    )
    .await;
    let Access::Keyless(found) = discover(&client(), &server).await else {
        panic!("expected a keyless sign-in");
    };
    let base = server.trim_end_matches("/mcp");
    assert_eq!(found.resource, server);
    assert_eq!(found.authorization_endpoint, format!("{base}/authorize"));
    assert_eq!(found.token_endpoint, format!("{base}/token"));
    assert_eq!(found.registration_endpoint, format!("{base}/register"));
    assert_eq!(found.scope.as_deref(), Some("read write"));
}

#[tokio::test]
async fn the_challenge_s_scope_wins_and_metadata_is_found_at_the_well_known_path() {
    let server = locked_server(
        r#"Bearer scope="files""#.to_owned(),
        json!({ "authorization_servers": ["{base}"], "scopes_supported": ["other"] }),
        authorization_server("{base}", true, Value::Null),
    )
    .await;
    let Access::Keyless(found) = discover(&client(), &server).await else {
        panic!("expected a keyless sign-in");
    };
    assert_eq!(found.scope.as_deref(), Some("files"));
}

#[tokio::test]
async fn a_server_that_registers_no_clients_needs_an_app() {
    let server = locked_server(
        "Bearer".to_owned(),
        json!({ "authorization_servers": ["{base}"] }),
        authorization_server("{base}", false, json!(["S256"])),
    )
    .await;
    assert_eq!(discover(&client(), &server).await, Access::NeedsApp);
}

#[tokio::test]
async fn a_server_without_pkce_needs_an_app() {
    let server = locked_server(
        "Bearer".to_owned(),
        json!({ "authorization_servers": ["{base}"] }),
        authorization_server("{base}", true, json!(["plain"])),
    )
    .await;
    assert_eq!(discover(&client(), &server).await, Access::NeedsApp);
}

#[tokio::test]
async fn a_server_with_no_authorization_metadata_is_unreachable() {
    let server = locked_server(
        "Bearer".to_owned(),
        json!({ "authorization_servers": ["{base}"] }),
        json!({ "issuer": "nobody" }),
    )
    .await;
    assert_eq!(discover(&client(), &server).await, Access::Unreachable);
}

#[tokio::test]
async fn a_bad_issuer_is_unreachable() {
    let server = locked_server(
        "Bearer".to_owned(),
        json!({ "authorization_servers": ["not a url"] }),
        json!({}),
    )
    .await;
    assert_eq!(discover(&client(), &server).await, Access::Unreachable);
}

fn token_router(seen: Seen, answer: Value, status: Status) -> Router {
    Router::new().route(
        "/token",
        post(move |body: String| {
            let (seen, answer) = (seen.clone(), answer.clone());
            async move {
                seen.lock().unwrap().push(body);
                (status, json_body(answer))
            }
        }),
    )
}

#[tokio::test]
async fn a_refresh_sends_the_secret_and_reads_the_new_tokens() {
    let seen = Seen::default();
    let (listener, base) = listen().await;
    serve(
        listener,
        token_router(
            seen.clone(),
            json!({ "access_token": "new", "refresh_token": "next", "expires_in": 60 }),
            Status::OK,
        ),
    );
    let before = chrono::Utc::now().timestamp();
    let tokens = refresh(
        &client(),
        &format!("{base}/token"),
        "client",
        Some("secret"),
        "https://app/mcp",
        "old",
    )
    .await
    .unwrap();
    assert_eq!(tokens.access_token, "new");
    assert_eq!(tokens.refresh_token.as_deref(), Some("next"));
    assert!(tokens.expires_at.unwrap() >= before + 60);
    let body = seen.lock().unwrap()[0].clone();
    assert_eq!(field(&body, "grant_type").as_deref(), Some("refresh_token"));
    assert_eq!(field(&body, "refresh_token").as_deref(), Some("old"));
    assert_eq!(field(&body, "client_secret").as_deref(), Some("secret"));
    assert_eq!(field(&body, "resource").as_deref(), Some("https://app/mcp"));
}

#[tokio::test]
async fn a_refused_refresh_says_why() {
    let seen = Seen::default();
    let (listener, base) = listen().await;
    serve(
        listener,
        token_router(
            seen.clone(),
            json!({ "error": "invalid_grant" }),
            Status::BAD_REQUEST,
        ),
    );
    let failed = refresh(&client(), &format!("{base}/token"), "c", None, "r", "old")
        .await
        .unwrap_err();
    assert_eq!(failed, "invalid_grant");
    assert!(field(&seen.lock().unwrap()[0], "client_secret").is_none());
}

#[tokio::test]
async fn an_answer_without_an_access_token_does_not_finish() {
    let (listener, base) = listen().await;
    serve(
        listener,
        token_router(
            Seen::default(),
            json!({ "token_type": "bearer" }),
            Status::OK,
        ),
    );
    let failed = refresh(&client(), &format!("{base}/token"), "c", None, "r", "old")
        .await
        .unwrap_err();
    assert_eq!(failed, "The app didn't finish the sign-in.");
}

#[tokio::test]
async fn a_token_endpoint_that_does_not_answer_says_so() {
    let (listener, base) = listen().await;
    drop(listener);
    let failed = refresh(&client(), &format!("{base}/token"), "c", None, "r", "old")
        .await
        .unwrap_err();
    assert_eq!(failed, "The app didn't answer. Try again.");
}

fn discovered(base: &str, scope: Option<&str>) -> Discovered {
    Discovered {
        resource: "https://app/mcp".to_owned(),
        authorization_endpoint: format!("{base}/authorize?prompt=consent"),
        token_endpoint: format!("{base}/token"),
        registration_endpoint: format!("{base}/register"),
        scope: scope.map(str::to_owned),
    }
}

fn query_of(url: &str, name: &str) -> Option<String> {
    url::Url::parse(url)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

async fn send(address: &str, line: &str) -> String {
    let target = url::Url::parse(address).unwrap();
    let mut socket =
        tokio::net::TcpStream::connect((target.host_str().unwrap(), target.port().unwrap()))
            .await
            .unwrap();
    socket
        .write_all(format!("{line}\r\nHost: x\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut answer = String::new();
    let _ = socket.read_to_string(&mut answer).await;
    answer
}

#[tokio::test]
async fn a_sign_in_registers_misty_and_trades_the_code_with_its_verifier() {
    let registered = Seen::default();
    let traded = Seen::default();
    let (listener, base) = listen().await;
    let router = token_router(
        traded.clone(),
        json!({ "access_token": "access", "expires_in": null }),
        Status::OK,
    )
    .route(
        "/register",
        post({
            let registered = registered.clone();
            move |body: String| {
                let registered = registered.clone();
                async move {
                    registered.lock().unwrap().push(body);
                    json_body(json!({ "client_id": "misty-1", "client_secret": "shh" }))
                }
            }
        }),
    );
    serve(listener, router);
    let found = discovered(&base, Some("read"));
    let http = client();
    let sign_in = begin(&http, &found, Some("https://misty/done".to_owned()))
        .await
        .unwrap();
    assert_eq!(sign_in.registered.client_id, "misty-1");
    let registration: Value = serde_json::from_str(&registered.lock().unwrap()[0]).unwrap();
    assert_eq!(registration["scope"], "read");
    assert_eq!(registration["token_endpoint_auth_method"], "none");
    let authorize = sign_in.authorize_url.clone();
    assert_eq!(query_of(&authorize, "prompt").as_deref(), Some("consent"));
    assert_eq!(
        query_of(&authorize, "client_id").as_deref(),
        Some("misty-1")
    );
    assert_eq!(query_of(&authorize, "scope").as_deref(), Some("read"));
    assert_eq!(
        query_of(&authorize, "code_challenge_method").as_deref(),
        Some("S256")
    );
    let redirect = query_of(&authorize, "redirect_uri").unwrap();
    let state = query_of(&authorize, "state").unwrap();
    let challenge = query_of(&authorize, "code_challenge").unwrap();
    let finishing = tokio::spawn({
        let found = found.clone();
        async move { sign_in.finish(&http, &found).await }
    });
    assert!(send(&redirect, "GET /favicon.ico HTTP/1.1")
        .await
        .contains("404"));
    let answer = send(
        &redirect,
        &format!("GET /callback?code=abc&state={state} HTTP/1.1"),
    )
    .await;
    assert!(answer.contains("Location: https://misty/done"));
    let tokens = finishing.await.unwrap().unwrap();
    assert_eq!(tokens.access_token, "access");
    assert!(tokens.refresh_token.is_none());
    assert!(tokens.expires_at.is_none());
    let body = traded.lock().unwrap()[0].clone();
    assert_eq!(field(&body, "code").as_deref(), Some("abc"));
    assert_eq!(field(&body, "client_secret").as_deref(), Some("shh"));
    assert_eq!(field(&body, "redirect_uri"), Some(redirect));
    assert_eq!(
        challenge_of(&field(&body, "code_verifier").unwrap()),
        challenge
    );
}

#[tokio::test]
async fn a_cancelled_sign_in_ends_without_trading() {
    let traded = Seen::default();
    let (listener, base) = listen().await;
    let router = token_router(traded.clone(), json!({ "access_token": "a" }), Status::OK).route(
        "/register",
        post(|| async { json_body(json!({ "client_id": "c" })) }),
    );
    serve(listener, router);
    let found = discovered(&base, None);
    let http = client();
    let sign_in = begin(&http, &found, None).await.unwrap();
    assert!(query_of(&sign_in.authorize_url, "scope").is_none());
    let redirect = query_of(&sign_in.authorize_url, "redirect_uri").unwrap();
    let state = query_of(&sign_in.authorize_url, "state").unwrap();
    let finishing = tokio::spawn({
        let found = found.clone();
        async move { sign_in.finish(&http, &found).await }
    });
    let answer = send(
        &redirect,
        &format!("GET /callback?error=access_denied&state={state} HTTP/1.1"),
    )
    .await;
    assert!(answer.contains("didn't finish"));
    assert_eq!(
        finishing.await.unwrap().unwrap_err(),
        "The sign-in was cancelled."
    );
    assert!(traded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_refused_registration_says_why() {
    let (listener, base) = listen().await;
    serve(
        listener,
        Router::new().route(
            "/register",
            post(|| async {
                (
                    Status::FORBIDDEN,
                    json_body(json!({ "error_description": "Registration is closed" })),
                )
            }),
        ),
    );
    let failed = begin(&client(), &discovered(&base, None), None)
        .await
        .err()
        .unwrap();
    assert_eq!(failed, "Registration is closed");
}

#[tokio::test]
async fn a_bad_sign_in_address_is_refused() {
    let (listener, base) = listen().await;
    serve(
        listener,
        Router::new().route(
            "/register",
            post(|| async { json_body(json!({ "client_id": "c" })) }),
        ),
    );
    let mut found = discovered(&base, None);
    found.authorization_endpoint = "nowhere".to_owned();
    let failed = begin(&client(), &found, None).await.err().unwrap();
    assert_eq!(failed, "The app gave a sign-in address Misty can't use.");
}

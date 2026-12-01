use axum::body::Body;

use super::*;

fn gate() -> StreamableHttpService<MistyServer, LocalSessionManager> {
    StreamableHttpService::new(
        || Err(std::io::Error::other("no app in tests")),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default(),
    )
}

fn initialize(authorization: Option<&str>) -> Request {
    let mut request = axum::http::Request::post("http://127.0.0.1:47600/mcp")
        .header(header::HOST, "127.0.0.1:47600")
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(value) = authorization {
        request = request.header(header::AUTHORIZATION, value);
    }
    request
        .body(Body::from(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        ))
        .unwrap()
}

async fn status(authorization: Option<&str>) -> StatusCode {
    serve(AxumState(gate()), initialize(authorization))
        .await
        .status()
}

fn token() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

#[tokio::test]
async fn a_request_without_a_token_misty_made_is_refused() {
    let unknown = token();

    assert_eq!(status(None).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        status(Some(&format!("Bearer {unknown}"))).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(status(Some("Bearer ")).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_runs_token_is_let_through_only_as_a_bearer_token() {
    let token = token();
    rebind(&token, &format!("run-{token}"));

    assert_ne!(
        status(Some(&format!("Bearer {token}"))).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        status(Some(&format!("Basic {token}"))).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(status(Some(&token)).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_token_stops_working_once_its_run_ends() {
    let (ended, running) = (token(), token());
    let (ended_run, running_run) = (format!("run-{ended}"), format!("run-{running}"));
    rebind(&ended, &ended_run);
    rebind(&running, &running_run);
    assert_ne!(
        status(Some(&format!("Bearer {ended}"))).await,
        StatusCode::UNAUTHORIZED
    );

    forget(&ended_run);

    assert_eq!(
        status(Some(&format!("Bearer {ended}"))).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(run_of(&ended), None);
    assert_ne!(
        status(Some(&format!("Bearer {running}"))).await,
        StatusCode::UNAUTHORIZED
    );
    forget(&running_run);
}

#[tokio::test]
async fn a_dropped_token_stops_working() {
    let token = token();
    rebind(&token, &format!("run-{token}"));

    drop_token(&token);

    assert_eq!(
        status(Some(&format!("Bearer {token}"))).await,
        StatusCode::UNAUTHORIZED
    );
}

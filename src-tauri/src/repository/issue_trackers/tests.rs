use super::*;
use crate::{
    agents::run_control::windows::note_window,
    browser::app_windows::{forget_current, set_current, WindowState},
};
use serde_json::{json, Value};
use tauri::Manager;

pub(super) async fn reply(req: reqwest::Request) -> Result<Value, String> {
    let url = req.url().as_str();
    assert!(!url.contains("fixture-token") && !url.contains('?'));
    let body = req
        .body()
        .and_then(reqwest::Body::as_bytes)
        .and_then(|b| serde_json::from_slice::<Value>(b).ok())
        .unwrap_or(Value::Null);
    match url {
        "https://api.linear.app/graphql" => {
            assert_eq!(req.headers()["authorization"], "lin_api_fixture-token");
            let query = body["query"].as_str().unwrap();
            let issue = json!({"id":"lin-213","identifier":"DEV-213","title":"Layout","state":{"name":"Todo"},"url":"https://linear.app/example/issue/DEV-213/test"});
            if query.contains("viewer") {
                Ok(json!({"data":{"viewer":{"id":"p","displayName":"Pat"}}}))
            } else if query.contains("searchIssues(") {
                assert_eq!(body["variables"]["term"], "layout");
                Ok(json!({"data":{"searchIssues":{"nodes":[issue]}}}))
            } else {
                assert_eq!(body["variables"]["id"], "DEV-213");
                Ok(json!({"data":{"issue":issue}}))
            }
        }
        "https://sample.atlassian.net/_edge/tenant_info" => {
            assert!(req.headers().get("authorization").is_none());
            Ok(json!({"cloudId":"tenant-1"}))
        }
        "https://api.atlassian.com/ex/jira/tenant-1/rest/api/3/myself" => {
            assert_eq!(req.headers()["authorization"], "Bearer fixture-token");
            Ok(json!({"accountId":"bob","displayName":"Bob"}))
        }
        "https://sample.atlassian.net/rest/api/3/myself" => {
            assert!(req.headers()["authorization"]
                .to_str()
                .unwrap()
                .starts_with("Basic "));
            Ok(json!({"accountId":"alice","displayName":"Alice"}))
        }
        "https://sample.atlassian.net/rest/api/3/search/jql" => {
            assert_eq!(req.method(), &reqwest::Method::POST);
            assert_eq!(body["jql"], r#"key = "QA-79" ORDER BY updated DESC"#);
            assert_eq!(body["maxResults"], 50);
            Ok(
                json!({"issues":[{"id":"79","key":"QA-79","fields":{"summary":"Fix","description":{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Read me"}]}]}}}]}),
            )
        }
        "https://rejected.atlassian.net/rest/api/3/myself" => {
            Ok(json!({"errors":[{"message":"fixture-token"}]}))
        }
        _ => panic!("unexpected tracker request"),
    }
}

#[test]
fn generates_valid_pkce_challenge() {
    let (verifier, challenge, state) = generate_pkce();
    assert!(!verifier.is_empty());
    assert!(!challenge.is_empty());
    assert!(!state.is_empty());
    assert_ne!(verifier, challenge);
}

#[test]
fn allow_only_canonical_jira_cloud_origins_and_literal_keys() {
    assert_eq!(
        provider::jira_site("https://Team.atlassian.net/").unwrap(),
        "https://team.atlassian.net"
    );
    for input in [
        "http://team.atlassian.net",
        "https://foo.bar.atlassian.net",
        "https://team.atlassian.net.example",
        "https://foo@team.atlassian.net",
        "https://team.atlassian.net:443",
        "https://a.atlassian.net?x",
        "https://a.atlassian.net#stuff",
        "https://a.atlassian.net/a/..",
        "https://a%2eb.atlassian.net",
        "https://a.atlassian.net/.",
        "https://a-.atlassian.net",
    ] {
        assert!(provider::jira_site(input).is_err());
    }
    assert!(!provider::key("../../rest"));
    assert_eq!(
        provider::jql("x\" OR project = PROJECT"),
        r#"summary ~ "x\" OR project = PROJECT" ORDER BY updated DESC"#
    );
}

fn request(value: Value) -> IssueTrackerConnectRequest {
    serde_json::from_value(value).unwrap()
}

#[tokio::test]
async fn connections_are_local_scoped_verified_and_revocable() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let label = "window-49341";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let view = || app.get_webview(label).unwrap();
    let scope = || json!(["account", "work", "a", "develop"]).to_string();
    let set = |space: Option<&str>| {
        set_current(
            label,
            WindowState {
                profile: "work".into(),
                window_id: "a".into(),
                space: space.map(str::to_owned),
            },
        )
    };
    set(Some("develop"));
    note_window(label, "wrong");
    assert!(repo_issue_tracker_status(view(), scope()).await.is_err());
    note_window(label, "account");
    assert!(repo_issue_tracker_status(
        view(),
        json!(["account", "other", "a", "develop"]).to_string()
    )
    .await
    .is_err());
    assert!(repo_issue_tracker_status(
        view(),
        json!(["account", "work", "other", "develop"]).to_string()
    )
    .await
    .is_err());
    let token = || {
        request(
            json!({"provider":"linear","action":"set_token","accessToken":"lin_api_fixture-token"}),
        )
    };
    repo_issue_tracker_connect(view(), scope(), token())
        .await
        .unwrap();
    assert!(repo_issue_tracker_connect(view(), scope(), token())
        .await
        .is_err());
    let connection = repo_issue_tracker_status(view(), scope())
        .await
        .unwrap()
        .remove(0);
    assert_eq!(connection.account_name.as_deref(), Some("Pat"));
    assert!(!serde_json::to_string(&connection)
        .unwrap()
        .contains("fixture-token"));
    let id = connection.connection_id.unwrap();
    let find = |input: &str| {
        repo_issue_tracker_search(
            view(),
            scope(),
            id.clone(),
            "linear".into(),
            Some(input.into()),
            None,
        )
    };
    assert_eq!(find("layout").await.unwrap()[0].key, "DEV-213");
    assert_eq!(find("DEV-213").await.unwrap()[0].title, "Layout");
    set(None);
    assert!(find("DEV-213").await.is_err());
    let personal = json!(["account", "work", "a", null]).to_string();
    assert!(!repo_issue_tracker_status(view(), personal).await.unwrap()[0].connected);
    set(Some("develop"));
    let disconnect =
        |rev: &str| request(json!({"provider":"linear","action":"disconnect","connectionId":rev}));
    assert!(
        repo_issue_tracker_connect(view(), scope(), disconnect("wrong"))
            .await
            .is_err()
    );
    repo_issue_tracker_connect(view(), scope(), disconnect(&id))
        .await
        .unwrap();
    repo_issue_tracker_connect(view(), scope(), token())
        .await
        .unwrap();
    assert!(find("layout").await.is_err());
    assert!(repo_issue_tracker_connect(view(), scope(), disconnect(&id))
        .await
        .is_err());
    let jira = |site: &str| {
        request(
            json!({"provider":"jira","action":"set_token","accessToken":"fixture-token","siteUrl":site,"email":"fixture@example.org"}),
        )
    };
    let err = repo_issue_tracker_connect(view(), scope(), jira("https://rejected.atlassian.net"))
        .await
        .unwrap_err();
    assert!(!err.contains("fixture-token"));
    assert!(!repo_issue_tracker_status(view(), scope()).await.unwrap()[1].connected);
    repo_issue_tracker_connect(view(), scope(), jira("https://sample.atlassian.net"))
        .await
        .unwrap();
    let id = repo_issue_tracker_status(view(), scope())
        .await
        .unwrap()
        .remove(1)
        .connection_id
        .unwrap();
    assert!(repo_issue_tracker_transition(
        view(),
        scope(),
        id.clone(),
        "jira".into(),
        "../browse".into(),
        "done".into()
    )
    .await
    .is_err());
    let issues = repo_issue_tracker_search(
        view(),
        scope(),
        id,
        "jira".into(),
        Some("qa-79".into()),
        Some(300),
    )
    .await
    .unwrap();
    assert_eq!(issues[0].description.as_deref(), Some("Read me"));
    assert_eq!(issues[0].url, "https://sample.atlassian.net/browse/QA-79");
    let id = repo_issue_tracker_status(view(), scope())
        .await
        .unwrap()
        .remove(1)
        .connection_id
        .unwrap();
    repo_issue_tracker_connect(
        view(),
        scope(),
        request(json!({"provider":"jira","action":"disconnect","connectionId":id})),
    )
    .await
    .unwrap();
    let scoped = request(
        json!({"provider":"jira","action":"set_token","siteUrl":"https://sample.atlassian.net","accessToken":"fixture-token"}),
    );
    assert_eq!(
        repo_issue_tracker_connect(view(), scope(), scoped)
            .await
            .unwrap()
            .account_name
            .as_deref(),
        Some("Bob")
    );
    forget_current(label);
}

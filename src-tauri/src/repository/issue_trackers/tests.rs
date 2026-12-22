use super::*;




use serde_json::{json, Value};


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


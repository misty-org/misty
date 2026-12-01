use super::*;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

type Answer = Arc<dyn Fn(&str) -> (u16, Value) + Send + Sync>;

struct FakeSkillsSh {
    seen: Arc<Mutex<Vec<String>>>,
    task: tokio::task::JoinHandle<()>,
}

impl FakeSkillsSh {
    async fn start(answer: Answer) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::env::set_var("MISTY_TEST_SKILLS_SH", &base);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let answer = Arc::clone(&answer);
                let log = Arc::clone(&log);
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    let mut buf = [0u8; 1024];
                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                        match socket.read(&mut buf).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => request.extend_from_slice(&buf[..n]),
                        }
                    }
                    let text = String::from_utf8_lossy(&request).into_owned();
                    let target = text.split_whitespace().nth(1).unwrap_or("").to_string();
                    log.lock().unwrap().push(target.clone());
                    let (status, body) = answer(&target);
                    let body = body.to_string();
                    let reply = format!(
                        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(reply.as_bytes()).await;
                });
            }
        });
        Self { seen, task }
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for FakeSkillsSh {
    fn drop(&mut self) {
        self.task.abort();
        std::env::remove_var("MISTY_TEST_SKILLS_SH");
    }
}

fn query_of(target: &str) -> String {
    target
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("q="))
        .unwrap_or("")
        .to_string()
}

fn hit(id: &str, installs: u64) -> Value {
    let (source, skill) = id.split_once(':').unwrap();
    json!({ "id": id, "source": source, "skillId": skill, "name": skill, "installs": installs })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_search_is_clamped_parsed_and_reports_rate_limits() {
    let _sandbox = Sandbox::new("skills-sh-search");
    let fake = FakeSkillsSh::start(Arc::new(|target: &str| match query_of(target).as_str() {
        "film" => (
            200,
            json!({ "count": 0, "skills": [
                { "source": "acme/tools", "skillId": "film", "installs": 5 },
                { "source": "skills.sh/odd" },
            ]}),
        ),
        "video" => (200, json!({ "count": 40, "query": "Video", "skills": [] })),
        _ => (429, json!({})),
    }))
    .await;
    let client = http_client().unwrap();

    let short = search_skills_sh(&client, " a ", 10.0, 0.0).await.unwrap();
    assert_eq!(
        short,
        json!({ "query": "a", "totalCount": 0, "skills": [] })
    );
    assert!(fake.seen().is_empty());

    let found = search_skills_sh(&client, "film", 999.0, -4.0)
        .await
        .unwrap();
    assert_eq!(found["query"], "film");
    assert_eq!(found["totalCount"].as_f64(), Some(1.0));
    let skills = found["skills"].as_array().unwrap();
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0]["key"], "acme/tools:film");
    assert_eq!(skills[0]["repoOwner"], "acme");
    assert_eq!(skills[0]["directory"], "film");
    assert_eq!(fake.seen(), ["/api/search?q=film&limit=50&offset=0"]);

    let counted = search_skills_sh(&client, "video", f64::NAN, f64::NAN)
        .await
        .unwrap();
    assert_eq!(counted["query"], "Video");
    assert_eq!(counted["totalCount"].as_f64(), Some(40.0));
    assert!(fake.seen()[1].ends_with("limit=20&offset=0"));

    let limited = search_skills_sh(&client, "busy", 5.0, 0.0)
        .await
        .unwrap_err();
    assert!(limited.is_rate_limited());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_popular_list_merges_every_seed_query_keeping_the_most_installed_copy() {
    let _sandbox = Sandbox::new("skills-sh-popular");
    let fake = FakeSkillsSh::start(Arc::new(|target: &str| match query_of(target).as_str() {
        "agent" => (
            200,
            json!({ "skills": [hit("acme/tools:film", 10), hit("acme/tools:notes", 5)] }),
        ),
        "code" => (
            200,
            json!({ "skills": [hit("Acme/Tools:Film", 30), hit("zed/kit:lint", 20)] }),
        ),
        "git" => (500, json!({})),
        _ => (200, json!({ "skills": [] })),
    }))
    .await;

    let popular = fetch_popular_skills_sh(true, 2.0).await.unwrap();
    assert_eq!(popular["cached"], false);
    let keys: Vec<&str> = popular["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|skill| skill["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["Acme/Tools:Film", "zed/kit:lint"]);
    assert_eq!(fake.seen().len(), POPULAR_SEED_QUERIES.len());
    assert!(fake
        .seen()
        .iter()
        .all(|target| target.contains("limit=30&offset=0")));

    let cached = fetch_popular_skills_sh(false, 0.0).await.unwrap();
    assert_eq!(cached["cached"], true);
    let installs: Vec<f64> = cached["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|skill| skill["installs"].as_f64().unwrap())
        .collect();
    assert_eq!(installs, [30.0, 20.0, 5.0]);
    assert_eq!(fake.seen().len(), POPULAR_SEED_QUERIES.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rate_limited_seed_query_fails_the_popular_list_and_keeps_no_cache() {
    let _sandbox = Sandbox::new("skills-sh-limited");
    let _fake = FakeSkillsSh::start(Arc::new(|target: &str| {
        if query_of(target) == "docs" {
            (403, json!({}))
        } else {
            (200, json!({ "skills": [hit("acme/tools:film", 1)] }))
        }
    }))
    .await;
    let failed = fetch_popular_skills_sh(true, 10.0).await.unwrap_err();
    assert!(failed.is_rate_limited());
    assert!(!popular_cache_path().exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_check_with_nothing_managed_records_an_empty_answer() {
    let _sandbox = Sandbox::new("updates-empty");
    let checked = check_updates(true).await.unwrap();
    assert_eq!(checked["cached"], false);
    assert_eq!(checked["updates"], json!({}));
    let stored = read_json(&updates_cache_path()).unwrap();
    assert_eq!(stored["fingerprint"], "");
    assert_eq!(stored["checkedAt"], checked["checkedAt"]);
    let again = check_updates(false).await.unwrap();
    assert_eq!(again["cached"], true);
}

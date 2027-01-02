use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::*;

const TOKEN: &str = "v1-abcdefghijklmnopqrstuvwxyz";
const HOST: &str = "misty.example.com";

/// Answers a few addresses with fixed JSON, and remembers what it was asked.
pub(in crate::files::project::server_wizard) struct FakeWeb {
    pub(in crate::files::project::server_wizard) url: String,
    asked: Arc<Mutex<Vec<String>>>,
}

impl FakeWeb {
    /// `answers` go by path and query. Anything else is refused the way Cloudflare does it.
    pub(in crate::files::project::server_wizard) async fn new(
        answers: &[(&str, u16, Value)],
    ) -> Self {
        let answers: HashMap<String, (u16, String)> = answers
            .iter()
            .map(|(path, status, body)| ((*path).to_owned(), (*status, body.to_string())))
            .collect();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let heard = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = Vec::new();
                let mut part = [0; 2048];
                while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                    match stream.read(&mut part).await {
                        Ok(0) | Err(_) => break,
                        Ok(size) => request.extend_from_slice(&part[..size]),
                    }
                }
                let request = String::from_utf8_lossy(&request).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                heard.lock().unwrap().push(request);
                let (status, body) = answers.get(&path).cloned().unwrap_or((
                    403,
                    json!({ "success": false, "errors": [{ "code": 10_000 }] }).to_string(),
                ));
                let _ = stream
                    .write_all(
                        format!(
                            "HTTP/1.1 {status} -\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .as_bytes(),
                    )
                    .await;
            }
        });
        Self { url, asked }
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

fn found(result: Value) -> Value {
    json!({ "success": true, "errors": [], "result": result })
}

fn ns(servers: &[&str]) -> Value {
    let records: Vec<Value> = servers
        .iter()
        .map(|server| json!({ "name": "example.com", "type": 2, "data": format!("{server}.") }))
        .collect();
    json!({ "Status": 0, "Answer": records })
}

/// Everything a good token can see. Tests change one answer at a time.
fn good() -> Vec<(&'static str, u16, Value)> {
    vec![
        ("/zones?name=misty.example.com", 200, found(json!([]))),
        (
            "/zones?name=example.com",
            200,
            found(
                json!([{ "id": "z1", "name": "example.com", "status": "active", "account": { "id": "a1" } }]),
            ),
        ),
        ("/accounts/a1/cfd_tunnel?per_page=1", 200, found(json!([]))),
        (
            "/accounts/a1/r2/buckets",
            200,
            found(json!({ "buckets": [] })),
        ),
        ("/accounts/a1/tokens?per_page=5", 200, found(json!([]))),
        (
            "/zones/z1/dns_records?name=misty.example.com",
            200,
            found(json!([])),
        ),
        (
            "/accounts/a1/tokens/verify",
            200,
            found(json!({ "id": "t1", "status": "active" })),
        ),
        (
            "/accounts/a1/tokens/t1",
            200,
            found(json!({ "policies": [groups("Write")] })),
        ),
    ]
}

fn groups(level: &str) -> Value {
    json!({ "effect": "allow", "permission_groups": [
        { "name": format!("Cloudflare Tunnel {level}") }, { "name": format!("Workers R2 Storage {level}") },
        { "name": format!("Account API Tokens {level}") }, { "name": "Zone Read" }, { "name": format!("DNS {level}") },
    ] })
}

async fn tested(
    change: Option<(&'static str, u16, Value)>,
) -> (TokenFacts, Vec<Problem>, Vec<String>) {
    let mut answers = good();
    if let Some(change) = change {
        answers.retain(|(path, ..)| *path != change.0);
        answers.push(change);
    }
    let web = FakeWeb::new(&answers).await;
    let (facts, problems) = token(&web.url, HOST, TOKEN).await;
    (facts, problems, web.asked())
}

#[tokio::test]
async fn a_good_token_has_no_problems_and_only_reads() {
    let (facts, problems, asked) = tested(None).await;
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(facts.zone.as_deref(), Some("example.com"));
    assert!(facts.storage_on && facts.write_checked);
    assert!(facts.permissions.iter().all(|granted| granted.ok) && facts.permissions.len() == 5);
    for request in &asked {
        assert!(request.starts_with("GET "));
        // It travels as a header, never in an address that something may write down.
        assert!(!request.lines().next().unwrap().contains(TOKEN));
        assert!(request.contains(TOKEN));
    }
}

#[tokio::test]
async fn says_what_the_token_lacks() {
    let refused = json!({ "success": false, "errors": [{ "code": 10_000 }] });
    let (facts, problems, _) = tested(Some((
        "/accounts/a1/cfd_tunnel?per_page=1",
        403,
        refused.clone(),
    )))
    .await;
    assert_eq!(
        facts.permissions[0],
        Granted {
            name: "Cloudflare Tunnel",
            ok: false
        }
    );
    assert_eq!(problems.len(), 1);
    assert!(problems[0].fix.contains("Cloudflare Tunnel: Edit"));

    let (_, problems, _) = tested(Some((
        "/accounts/a1/tokens/t1",
        200,
        found(json!({ "policies": [groups("Read")] })),
    )))
    .await;
    assert_eq!(problems.len(), 4);
    assert!(problems
        .iter()
        .all(|problem| problem.what.contains("not change it")));

    // A token that may not look at itself can still be good. The install finds out.
    let (facts, problems, _) =
        tested(Some(("/accounts/a1/tokens/verify", 403, refused.clone()))).await;
    assert!(!facts.write_checked && problems.is_empty());

    let (facts, problems, _) = tested(Some(("/zones?name=misty.example.com", 403, refused))).await;
    assert_eq!((facts.zone, problems.len()), (None, 1));
    assert!(problems[0].what.contains("accept that token"));
}

#[tokio::test]
async fn storage_that_is_off_is_not_a_missing_permission() {
    let off = json!({ "success": false, "errors": [{ "code": STORAGE_OFF }] });
    let (facts, problems, _) = tested(Some(("/accounts/a1/r2/buckets", 403, off))).await;
    assert!(!facts.storage_on && facts.permissions[1].ok);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].fix.contains("payment method"));
}

#[tokio::test]
async fn an_address_in_use_is_never_taken_over() {
    let record = |kind: &str, content: &str| found(json!([{ "type": kind, "content": content }]));
    const RECORDS: &str = "/zones/z1/dns_records?name=misty.example.com";
    let (_, problems, _) = tested(Some((RECORDS, 200, record("A", "203.0.113.9")))).await;
    assert!(problems[0].what.contains("already points"));
    let (_, problems, _) = tested(Some((
        RECORDS,
        200,
        record("CNAME", "abc.cfargotunnel.com"),
    )))
    .await;
    assert!(problems.is_empty());
}

#[tokio::test]
async fn a_domain_that_waits_or_that_the_token_cannot_see() {
    let waiting = json!([{ "id": "z1", "name": "example.com", "status": "pending", "account": { "id": "a1" } }]);
    let (_, problems, _) = tested(Some(("/zones?name=example.com", 200, found(waiting)))).await;
    assert!(problems[0].what.contains("active"));
    let (_, problems, _) = tested(Some(("/zones?name=example.com", 200, found(json!([]))))).await;
    assert!(problems[0].fix.contains("Zone Resources"));
    let two = json!([{ "id": "1" }, { "id": "2" }]);
    let (_, problems, _) = tested(Some(("/zones?name=example.com", 200, found(two)))).await;
    assert!(problems[0].what.contains("more than one"));
}

#[tokio::test]
async fn finds_the_domain_of_an_address_and_where_it_is() {
    let none = json!({ "Status": 0 });
    let web = FakeWeb::new(&[
        ("/?name=misty.example.com&type=NS", 200, none.clone()),
        (
            "/?name=example.com&type=NS",
            200,
            ns(&["b.ns.cloudflare.com", "a.ns.cloudflare.com"]),
        ),
        ("/?name=misty.other.com&type=NS", 200, none.clone()),
        ("/?name=other.com&type=NS", 200, ns(&["ns1.registrar.test"])),
        ("/?name=misty.nobody.com&type=NS", 200, none.clone()),
        ("/?name=nobody.com&type=NS", 200, none),
    ])
    .await;
    let (facts, problems) = domain(&web.url, HOST).await;
    assert!(facts.on_cloudflare && problems.is_empty());
    assert_eq!(
        facts.name_servers,
        ["a.ns.cloudflare.com", "b.ns.cloudflare.com"]
    );
    let (facts, problems) = domain(&web.url, "misty.other.com").await;
    assert_eq!(
        (facts.domain.as_deref(), facts.on_cloudflare),
        (Some("other.com"), false)
    );
    assert!(problems[0].what.contains("ns1.registrar.test"));
    let (facts, problems) = domain(&web.url, "misty.nobody.com").await;
    assert_eq!(facts, DomainFacts::default());
    assert!(problems[0].what.contains("nobody.com"));
}

#[test]
fn an_address_is_only_a_name() {
    assert_eq!(checked_hostname(" Misty.Example.com. ").unwrap(), HOST);
    for wrong in [
        "",
        "misty",
        "https://misty.example.com",
        "misty.example.com/x",
        "a..com",
        "-a.com",
        "203.0.113.5",
        "a b.com",
        "a.com;id",
    ] {
        assert!(checked_hostname(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn a_token_is_one_plain_word() {
    assert_eq!(checked_token(&format!(" {TOKEN}\n")).unwrap(), TOKEN);
    for wrong in [
        "",
        "short",
        "has a space in the middle",
        "quote'quote'quote'quote",
        "line\nline\nline\nline\nline",
    ] {
        assert!(checked_token(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn a_name_that_only_starts_the_same_does_not_count() {
    let groups = ["dns settings write".to_owned(), "zone read".to_owned()];
    assert_eq!(may_write(&groups, "DNS"), None);
    assert_eq!(may_write(&groups, "Zone"), Some(false));
    assert_eq!(may_write(&groups, "Cloudflare Tunnel"), None);
}

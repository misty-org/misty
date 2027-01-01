use super::*;
#[test]
fn rerunning_setup_preserves_unrelated_routes() {
    let before = json!({"config": {"originRequest": {"connectTimeout": 15}, "ingress": [
        {"hostname":"other.example.com", "service":"http://other:80"},
        {"service":"http_status:404"}
    ]}});
    let first = merge_ingress(&before, "api.example.com", "http://misty-api:8080").unwrap();
    assert_eq!(first["ingress"].as_array().unwrap().len(), 3);
    assert_eq!(first["ingress"][0], before["config"]["ingress"][0]);
    assert_eq!(first["originRequest"], before["config"]["originRequest"]);
    let second = merge_ingress(
        &json!({"config":first}),
        "api.example.com",
        "http://misty-api:8080",
    )
    .unwrap();
    assert_eq!(first, second);
    assert!(merge_ingress(&before, "other.example.com", "http://misty-api:8080").is_err());
}

#[test]
fn rerunning_setup_drops_the_retired_rooms_and_calls_routes() {
    let mut config = json!({"ingress": [
        {"hostname":"api.example.com","path":"^/v1/collab(/|$)","service":"http://misty-collab:8090"},
        {"hostname":"api.example.com","service":"http://misty-api:8080"},
        {"hostname":"api-calls.example.com","service":"http://livekit:7880"},
        {"hostname":"other.example.com","service":"http://other:80"},
        {"service":"http_status:404"}
    ]})
    .as_object()
    .cloned()
    .unwrap();
    drop_retired_routes(&mut config, "api.example.com");
    assert_eq!(
        config["ingress"],
        json!([
            {"hostname":"api.example.com","service":"http://misty-api:8080"},
            {"hostname":"other.example.com","service":"http://other:80"},
            {"service":"http_status:404"}
        ])
    );
}

const ACCOUNT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const ZONE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn options(apply: bool) -> Options {
    Options {
        apply,
        hostname: Some("api.example.com".into()),
        tunnel_name: None,
    }
}

#[derive(Default)]
struct Cloudflare {
    tunnels: Vec<Value>,
    dns: Vec<Value>,
    config: Value,
    buckets: Vec<Value>,
    tokens: Vec<Value>,
    calls: Vec<(String, String)>,
}
impl Cloudflare {
    fn request(&mut self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        self.calls.push((method.to_owned(), path.to_owned()));
        match (method, path) {
            ("GET", p) if p.starts_with("zones?name=") => {
                if p == "zones?name=example.com" {
                    Ok(json!([{"id":ZONE, "name":"example.com", "account":{"id":ACCOUNT}}]))
                } else {
                    Ok(json!([]))
                }
            }
            ("GET", p) if p.contains("/r2/buckets?") => Ok(json!({"buckets": self.buckets})),
            ("POST", p) if p.ends_with("/r2/buckets") => {
                self.buckets.push(body.unwrap());
                Ok(json!({}))
            }
            ("PUT", p) if p.ends_with("/cors") => Ok(json!({})),
            ("GET", p) if p.contains("/tokens?") => Ok(json!(self.tokens)),
            ("GET", p) if p.ends_with("/tokens/permission_groups") => Ok(
                json!([{"id":"other","name":"Other"}, {"id":"r2-write","name":"Workers R2 Storage Bucket Item Write"}]),
            ),
            ("POST", p) if p.ends_with("/tokens") => {
                let mut token = body.unwrap();
                assert_eq!(
                    token["policies"][0]["permission_groups"][0]["id"],
                    "r2-write"
                );
                token["id"] = json!("fixture-key");
                self.tokens.push(token.clone());
                token["value"] = json!("fixture-key-value");
                Ok(token)
            }
            ("PUT", p) if p.ends_with("/value") => Ok(json!("rolled-key-value")),
            ("GET", p) if p.contains("/tokens/") => {
                let id = p.rsplit('/').next().unwrap();
                if self.tokens.iter().any(|t| t["id"] == id) {
                    Ok(json!({"id": id}))
                } else {
                    bail!("no such token")
                }
            }
            ("GET", p) if p.contains("/cfd_tunnel?") => Ok(json!(self.tunnels)),
            ("GET", p) if p.contains("/dns_records?") => {
                let name = p
                    .split_once("name=")
                    .map(|(_, name)| name)
                    .unwrap_or_default();
                let found: Vec<&Value> = self.dns.iter().filter(|r| r["name"] == name).collect();
                Ok(json!(found))
            }
            ("GET", p) if p.ends_with("/configurations") => Ok(self.config.clone()),
            ("POST", p) if p.ends_with("/cfd_tunnel") => {
                let mut tunnel = body.unwrap();
                tunnel["id"] = json!("fixture-tunnel");
                self.tunnels.push(tunnel.clone());
                Ok(tunnel)
            }
            ("PUT", p) if p.ends_with("/configurations") => {
                self.config = body.unwrap();
                Ok(self.config.clone())
            }
            ("POST", p) if p.ends_with("/dns_records") => {
                let mut record = body.unwrap();
                record["id"] = json!(format!("fixture-record-{}", self.dns.len()));
                self.dns.push(record.clone());
                Ok(record)
            }
            ("PATCH", p) if p.contains("/dns_records/") => {
                let id = p.rsplit('/').next().unwrap();
                let record = self.dns.iter_mut().find(|r| r["id"] == id).unwrap();
                record["proxied"] = json!(true);
                Ok(record.clone())
            }
            ("GET", p) if p.ends_with("/token") => Ok(json!("fixture-connector-token")),
            _ => panic!("unexpected Cloudflare request: {method} {path}"),
        }
    }
    fn run(&mut self, workspace: &Workspace, options: Options) -> Result<()> {
        let values = environment::settings(workspace)?;
        provision(
            workspace,
            options,
            values,
            "fixture-api-token".into(),
            |method, path, body| self.request(method, path, body),
        )
    }
    fn only_reads(&self) -> bool {
        self.calls.iter().all(|(method, _)| method == "GET")
    }
}

#[test]
fn development_provisions_the_tunnel_and_container_origin() {
    let temporary = tempfile::tempdir().unwrap();
    let workspace = Workspace::from_root(temporary.path().to_owned()).unwrap();
    let mut cloudflare = Cloudflare::default();
    cloudflare.run(&workspace, options(true)).unwrap();
    let values = environment::settings(&workspace).unwrap();
    assert!(!cloudflare
        .calls
        .iter()
        .any(|(_, path)| path.contains("workers")));
    assert_eq!(values["MISTY_URL"], "api.example.com");
    assert_eq!(cloudflare.tunnels[0]["name"], "misty-api-example-com");
    assert_eq!(
        cloudflare.config["config"]["ingress"],
        json!([
            {"hostname":"api.example.com","service":"http://misty-api:8080"},
            {"service":"http_status:404"}
        ])
    );
    assert!(!values.contains_key("MISTY_DEV_CALLS_HOSTNAME"));
    assert_eq!(cloudflare.dns.len(), 1);
    assert_eq!(
        cloudflare.buckets,
        [json!({"name":"misty-dev-api-example-com"})]
    );
    assert_eq!(values["R2_BUCKET"], "misty-dev-api-example-com");
    assert_eq!(
        values["R2_ENDPOINT"],
        format!("https://{ACCOUNT}.r2.cloudflarestorage.com")
    );
    assert_eq!(values["R2_ACCESS_KEY"], "fixture-key");
    assert_eq!(values["R2_SECRET_KEY"].len(), 64);
    assert_ne!(values["R2_SECRET_KEY"], "fixture-key-value");
    assert!(cloudflare.tokens[0]["policies"][0]["resources"]
        [format!("com.cloudflare.edge.r2.bucket.{ACCOUNT}_default_misty-dev-api-example-com")]
    .is_string());
    assert_eq!(
        environment::policy(&workspace)["MISTY_URL"],
        "api.example.com"
    );
    assert!(!values.contains_key("CLOUDFLARE_ACCOUNT_ID"));
}

#[test]
fn a_lost_bucket_key_is_rolled_rather_than_made_again() {
    let temporary = tempfile::tempdir().unwrap();
    let workspace = Workspace::from_root(temporary.path().to_owned()).unwrap();
    let mut cloudflare = Cloudflare {
        tokens: vec![json!({"id":"old-key","name":"misty-dev-api-example-com key"})],
        ..Default::default()
    };
    cloudflare.run(&workspace, options(true)).unwrap();
    let values = environment::settings(&workspace).unwrap();
    assert_eq!(values["R2_ACCESS_KEY"], "old-key");
    assert_eq!(cloudflare.tokens.len(), 1);
    assert!(development_bucket(&format!("{}.example.com", "a".repeat(80))).len() <= 63);
}

#[test]
fn development_rerun_is_repeatable() {
    let temporary = tempfile::tempdir().unwrap();
    let workspace = Workspace::from_root(temporary.path().to_owned()).unwrap();
    let mut cloudflare = Cloudflare::default();
    cloudflare.run(&workspace, options(true)).unwrap();
    let config_before = cloudflare.config.clone();
    cloudflare.calls.clear();
    let mut rerun = options(true);
    rerun.hostname = None;
    cloudflare.run(&workspace, rerun).unwrap();
    assert_eq!(cloudflare.config, config_before);
    assert_eq!(cloudflare.tunnels.len(), 1);
    assert_eq!(cloudflare.dns.len(), 1);
    assert!(!cloudflare.calls.iter().any(|(method, _)| method == "POST"));
}

#[test]
fn conflicting_dns_is_rejected_before_writes() {
    let temporary = tempfile::tempdir().unwrap();
    let workspace = Workspace::from_root(temporary.path().to_owned()).unwrap();
    let mut cloudflare = Cloudflare {
        dns: vec![json!({"type":"A", "name":"api.example.com", "content":"192.0.2.1"})],
        ..Default::default()
    };
    assert!(cloudflare
        .run(&workspace, options(true))
        .unwrap_err()
        .to_string()
        .contains("DNS hostname"));
    assert!(cloudflare.only_reads());
}

fn run_in_temp(cloudflare: &mut Cloudflare, options: Options) -> Result<()> {
    let temporary = tempfile::tempdir().unwrap();
    let workspace = Workspace::from_root(temporary.path().to_owned()).unwrap();
    cloudflare.run(&workspace, options)
}

#[test]
fn a_dry_run_only_reads() {
    let mut cloudflare = Cloudflare::default();
    run_in_temp(&mut cloudflare, options(false)).unwrap();
    assert!(cloudflare.only_reads());
    assert!(cloudflare.tunnels.is_empty());
}

#[test]
fn the_hostname_must_be_in_the_zone() {
    let mut cloudflare = Cloudflare::default();
    let mut elsewhere = options(true);
    elsewhere.hostname = Some("api.other.com".into());
    let failure = run_in_temp(&mut cloudflare, elsewhere).unwrap_err();
    assert!(failure.to_string().contains("no Cloudflare zone"));
    let mut quoted = options(true);
    quoted.tunnel_name = Some("it's".into());
    assert!(run_in_temp(&mut cloudflare, quoted)
        .unwrap_err()
        .to_string()
        .contains("invalid tunnel name"));
    assert!(cloudflare.only_reads());
}

#[test]
fn tunnels_must_be_unique_and_cloudflare_managed() {
    let tunnel = json!({"name":"misty-api-example-com","id":"t1","config_src":"local"});
    let mut cloudflare = Cloudflare {
        tunnels: vec![tunnel.clone(), tunnel.clone()],
        ..Default::default()
    };
    assert!(run_in_temp(&mut cloudflare, options(true))
        .unwrap_err()
        .to_string()
        .contains("multiple tunnels"));
    cloudflare.tunnels = vec![tunnel];
    assert!(run_in_temp(&mut cloudflare, options(true))
        .unwrap_err()
        .to_string()
        .contains("locally managed"));
    assert!(cloudflare.only_reads());
}

#[test]
fn an_existing_tunnel_and_record_are_reused_and_proxied() {
    let mut cloudflare = Cloudflare {
        tunnels: vec![json!({"name":"custom","id":"t1","config_src":"cloudflare"})],
        dns: vec![json!({
            "id":"r1",
            "type":"CNAME",
            "name":"api.example.com",
            "content":"t1.cfargotunnel.com",
            "proxied":false
        })],
        config: json!({"config":{"ingress":[{"service":"http_status:404"}]}}),
        ..Default::default()
    };
    let mut named = options(true);
    named.tunnel_name = Some("custom".into());
    run_in_temp(&mut cloudflare, named).unwrap();
    assert!(cloudflare
        .calls
        .iter()
        .any(|(method, path)| method == "PATCH" && path.ends_with("/dns_records/r1")));
    assert!(!cloudflare
        .calls
        .iter()
        .any(|(method, path)| method == "POST" && path.ends_with("/cfd_tunnel")));
    assert_eq!(cloudflare.dns[0]["proxied"], true);
}

#[test]
fn several_dns_records_for_the_host_are_a_conflict() {
    let record = json!({"type":"CNAME","name":"api.example.com","content":"x"});
    let mut cloudflare = Cloudflare {
        dns: vec![record.clone(), record],
        ..Default::default()
    };
    assert!(run_in_temp(&mut cloudflare, options(true))
        .unwrap_err()
        .to_string()
        .contains("multiple DNS records"));
}

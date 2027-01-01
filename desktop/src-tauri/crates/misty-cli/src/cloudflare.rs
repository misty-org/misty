mod provisioning;
use provisioning::find_zone;
pub use provisioning::{setup, Options};

use crate::{environment, workspace::Workspace};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};

fn request(token: &str, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
    request_url(
        token,
        method,
        &format!("https://api.cloudflare.com/client/v4/{path}"),
        body,
    )
}
fn request_url(token: &str, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
    if token.contains(['\n', '\r', '"', '\\']) {
        bail!("invalid Cloudflare token format");
    }
    let mut command = Command::new("curl");
    command.args([
        "--silent",
        "--show-error",
        "--max-time",
        "30",
        "--config",
        "-",
        "--request",
        method,
        "--url",
        path,
    ]);
    let mut config = format!(
        "header = \"Authorization: Bearer {token}\"\nheader = \"Content-Type: application/json\"\n"
    );
    if let Some(body) = body {
        config.push_str(&format!(
            "data = {}\n",
            serde_json::to_string(&body.to_string())?
        ));
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("install curl to use Cloudflare setup")?;
    child
        .stdin
        .take()
        .context("could not open curl stdin")?
        .write_all(config.as_bytes())?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        bail!("Cloudflare request failed or timed out; check connectivity");
    }
    let response: Value =
        serde_json::from_slice(&output.stdout).context("invalid Cloudflare response")?;
    if response["success"] != true {
        let codes: Vec<i64> = response["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e["code"].as_i64())
            .collect();
        bail!("Cloudflare rejected {method} {path} (codes {codes:?}); verify token permissions and account/zone access");
    }
    Ok(response["result"].clone())
}
fn value(values: &BTreeMap<String, String>, name: &str) -> Result<String> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| values.get(name).filter(|v| !v.is_empty()).cloned())
        .with_context(|| format!("{name} is missing; set it in your environment or save it using misty dev env set {name} (value from stdin)"))
}
fn id(value: &str) -> Result<()> {
    if value.len() != 32 || !value.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("account and zone IDs must contain 32 hexadecimal characters");
    }
    Ok(())
}
fn hostname(value: &str) -> Result<()> {
    if !value.contains('.')
        || value.len() > 253
        || value.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
    {
        bail!("use a DNS hostname such as api.example.com, without scheme or path");
    }
    Ok(())
}
pub fn check(workspace: &Workspace) -> Result<()> {
    let values = environment::settings(workspace)?;
    let token = value(&values, "CLOUDFLARE_API_TOKEN")?;
    let host = value(&values, "MISTY_URL")?.to_lowercase();
    hostname(&host)?;
    let (_, _, account) = find_zone(
        &mut |method: &str, path: &str, body| request(&token, method, path, body),
        &host,
    )?;
    request(
        &token,
        "GET",
        &format!("accounts/{account}/cfd_tunnel?is_deleted=false&per_page=1"),
        None,
    )?;
    value(&values, "CLOUDFLARE_TUNNEL_TOKEN")?;
    let bucket = value(&values, "R2_BUCKET")?;
    bucket_name(&bucket)?;
    request(
        &token,
        "GET",
        &format!("accounts/{account}/r2/buckets/{bucket}"),
        None,
    )?;
    for name in ["R2_ENDPOINT", "R2_ACCESS_KEY", "R2_SECRET_KEY"] {
        value(&values, name)?;
    }
    Ok(())
}
pub fn set_r2_cors(workspace: &Workspace, bucket: &str, policy: &Value) -> Result<()> {
    bucket_name(bucket)?;
    let values = environment::settings(workspace)?;
    let token = value(&values, "CLOUDFLARE_API_TOKEN")?;
    let account = endpoint_account(&value(&values, "R2_ENDPOINT")?)?;
    id(&account)?;
    let path = format!("accounts/{account}/r2/buckets/{bucket}/cors");
    request(&token, "PUT", &path, Some(policy.clone()))?;
    let current = request(&token, "GET", &path, None)?;
    println!("{}", serde_json::to_string_pretty(&current)?);
    println!("Updated the CORS rules of bucket {bucket}.");
    Ok(())
}

fn endpoint_account(endpoint: &str) -> Result<String> {
    url::Url::parse(endpoint)
        .ok()
        .and_then(|url| {
            url.host_str()
                .and_then(|host| host.strip_suffix(".r2.cloudflarestorage.com"))
                .and_then(|rest| rest.split('.').next())
                .map(str::to_owned)
        })
        .context("R2_ENDPOINT must be https://<account>.r2.cloudflarestorage.com")
}

fn bucket_name(value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    if !(3..=63).contains(&bytes.len())
        || !bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
        || bytes.first() == Some(&b'-')
        || bytes.last() == Some(&b'-')
    {
        bail!("R2_BUCKET must be a bucket name: 3 to 63 lowercase letters, digits or hyphens");
    }
    Ok(())
}

pub fn public_health(workspace: &Workspace) -> Result<()> {
    let values = environment::settings(workspace)?;
    let origin = environment::dev_origin(&values)
        .context("MISTY_URL is required: set it in misty.conf [server]")?;
    let output = crate::process::CommandSpec::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            "15",
            &format!("{}/health", origin.trim_end_matches('/')),
        ])
        .capture(&workspace.server)?;
    let health: Value =
        serde_json::from_str(&output).context("public health endpoint did not return JSON")?;
    if health["status"] != "ok" {
        bail!("public API health is not ready");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{self, Fake};

    fn workspace(root: &std::path::Path) -> Workspace {
        Workspace {
            root: root.to_path_buf(),
            misty: root.to_path_buf(),
            server: root.to_path_buf(),
            website: root.to_path_buf(),
            features: root.join("desktop/src/features"),
            cli: root.join("cli"),
            cloud: root.join("misty-cloud"),
        }
    }

    fn without_cloudflare_env<T>(run: impl FnOnce() -> T) -> T {
        test_support::fake_tools();
        let _guard = test_support::env_lock();
        let names = [
            "CLOUDFLARE_API_TOKEN",
            "CLOUDFLARE_ACCOUNT_ID",
            "CLOUDFLARE_TUNNEL_TOKEN",
            "MISTY_URL",
            "R2_ENDPOINT",
            "R2_BUCKET",
        ];
        let previous: Vec<_> = names.iter().map(std::env::var_os).collect();
        for name in names {
            std::env::remove_var(name);
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        for (name, value) in names.iter().zip(previous) {
            if let Some(value) = value {
                std::env::set_var(name, value);
            }
        }
        result.unwrap_or_else(|failure| std::panic::resume_unwind(failure))
    }

    #[test]
    fn api_errors_do_not_echo_remote_messages_or_tokens() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut buffer = [0; 4096];
            let length = stream.read(&mut buffer).unwrap();
            let input = String::from_utf8_lossy(&buffer[..length]);
            assert!(input.contains("Authorization: Bearer fixture-token"));
            let body = r#"{"success":false,"errors":[{"code":10000,"message":"fixture-token"}]}"#;
            write!(
                stream,
                "HTTP/1.1 403 Forbidden\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        let error = request_url(
            "fixture-token",
            "GET",
            &format!("http://{address}/test"),
            None,
        )
        .unwrap_err()
        .to_string();
        server.join().unwrap();
        assert!(error.contains("10000"));
        assert!(!error.contains("fixture-token"));
    }

    #[test]
    fn invalid_tokens_never_reach_curl_or_the_error() {
        let error = request("bad\ntoken", "GET", "zones", None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("invalid Cloudflare token format"));
        assert!(!error.contains("bad"));
    }

    #[test]
    fn values_come_from_the_shell_before_the_settings() {
        let values = BTreeMap::from([
            ("MISTY_TEST_CF_VALUE".to_string(), "saved".to_string()),
            ("MISTY_TEST_CF_EMPTY".to_string(), String::new()),
        ]);
        let _guard = test_support::env_lock();
        assert_eq!(value(&values, "MISTY_TEST_CF_VALUE").unwrap(), "saved");
        std::env::set_var("MISTY_TEST_CF_VALUE", "shell");
        assert_eq!(value(&values, "MISTY_TEST_CF_VALUE").unwrap(), "shell");
        std::env::remove_var("MISTY_TEST_CF_VALUE");
        assert!(value(&values, "MISTY_TEST_CF_EMPTY").is_err());
        assert!(value(&values, "MISTY_TEST_CF_MISSING").is_err());
    }

    #[test]
    fn check_and_cors_need_a_token_a_hostname_and_an_endpoint() {
        let fake = Fake::new();
        let workspace = workspace(&fake.root);
        without_cloudflare_env(|| {
            assert!(check(&workspace)
                .unwrap_err()
                .to_string()
                .contains("CLOUDFLARE_API_TOKEN"));
            assert!(set_r2_cors(&workspace, "Bad_Bucket", &serde_json::json!({})).is_err());
            environment::set(&workspace, "CLOUDFLARE_API_TOKEN", "token").unwrap();
            assert!(check(&workspace)
                .unwrap_err()
                .to_string()
                .contains("MISTY_URL"));
            assert!(set_r2_cors(&workspace, "library", &serde_json::json!({}))
                .unwrap_err()
                .to_string()
                .contains("R2_ENDPOINT"));
            environment::set(&workspace, "R2_ENDPOINT", "https://example.com").unwrap();
            assert!(set_r2_cors(&workspace, "library", &serde_json::json!({}))
                .unwrap_err()
                .to_string()
                .contains("<account>"));
            environment::set(
                &workspace,
                "R2_ENDPOINT",
                "https://0123456789abcdef0123456789abcdef.r2.cloudflarestorage.com",
            )
            .unwrap();
            environment::set_policy(&workspace, "MISTY_URL", "api.example.com").unwrap();
            assert!(check(&workspace)
                .unwrap_err()
                .to_string()
                .contains("Cloudflare response"));
            assert!(
                set_r2_cors(&workspace, "library", &serde_json::json!({"rules": []}))
                    .unwrap_err()
                    .to_string()
                    .contains("Cloudflare response")
            );
        });
        assert_eq!(
            endpoint_account(
                "https://0123456789abcdef0123456789abcdef.eu.r2.cloudflarestorage.com"
            )
            .unwrap(),
            "0123456789abcdef0123456789abcdef"
        );
    }

    #[test]
    fn public_health_asks_the_https_origin() {
        let fake = Fake::new();
        let workspace = workspace(&fake.root);
        without_cloudflare_env(|| {
            assert!(public_health(&workspace).is_err());
            environment::set_policy(&workspace, "MISTY_URL", "api.example.com").unwrap();
            fake.answer("curl", "{\"status\":\"ok\"}");
            public_health(&workspace).unwrap();
            fake.answer("curl", "{\"status\":\"starting\"}");
            assert!(public_health(&workspace).is_err());
            fake.answer("curl", "<html>");
            assert!(public_health(&workspace)
                .unwrap_err()
                .to_string()
                .contains("JSON"));
            fake.fail("curl", 22);
            assert!(public_health(&workspace).is_err());
        });
        assert!(fake.called(
            "curl --fail --silent --show-error --max-time 15 https://api.example.com/health"
        ));
    }

    #[test]
    fn validates_resource_identifiers() {
        assert!(id("bad/path").is_err());
        assert!(hostname("https://api.example.com").is_err());
        assert!(hostname("api.example.com").is_ok());
        assert!(hostname("a..com").is_err());
        assert!(hostname("-a.com").is_err());
        assert!(hostname("localhost").is_err());
        assert!(id("0123456789abcdef0123456789abcdef").is_ok());
        assert!(bucket_name("ab").is_err());
        assert!(bucket_name("misty-cloud-library").is_ok());
        assert!(bucket_name("Misty").is_err());
        assert!(bucket_name("a/b").is_err());
        assert!(bucket_name("-misty").is_err());
    }
}

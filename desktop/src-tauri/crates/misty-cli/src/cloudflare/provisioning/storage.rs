use super::*;
use sha2::{Digest, Sha256};

const R2_WRITE: &str = "Workers R2 Storage Bucket Item Write";

const ORIGINS: [&str; 7] = [
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
    "http://localhost:5173",
    "http://127.0.0.1:5173",
    "http://localhost:5174",
    "http://127.0.0.1:5174",
];

pub(super) fn development_bucket(host: &str) -> String {
    let mut bucket: String = format!("misty-dev-{}", host.replace('.', "-"))
        .chars()
        .take(63)
        .collect();
    while bucket.ends_with('-') {
        bucket.pop();
    }
    bucket
}

pub(super) fn development_storage(
    request: &mut impl FnMut(&str, &str, Option<Value>) -> Result<Value>,
    account: &str,
    bucket: &str,
    values: &BTreeMap<String, String>,
) -> Result<(String, String)> {
    crate::cloudflare::bucket_name(bucket)?;
    let listed = request(
        "GET",
        &format!("accounts/{account}/r2/buckets?name_contains={bucket}&per_page=1000"),
        None,
    )?;
    let exists = listed["buckets"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|found| found["name"] == bucket);
    if !exists {
        request(
            "POST",
            &format!("accounts/{account}/r2/buckets"),
            Some(json!({ "name": bucket })),
        )?;
    }
    request(
        "PUT",
        &format!("accounts/{account}/r2/buckets/{bucket}/cors"),
        Some(json!({"rules": [{
            "allowed": {
                "origins": ORIGINS,
                "methods": ["GET", "HEAD", "PUT"],
                "headers": [
                    "content-type",
                    "x-amz-checksum-sha256",
                    "x-amz-meta-misty-library-sha256"
                ]
            },
            "exposeHeaders": ["etag", "x-amz-checksum-sha256"],
            "maxAgeSeconds": 3600
        }]})),
    )?;
    let saved = |name: &str| values.get(name).filter(|value| !value.is_empty());
    if let (Some(access), Some(secret)) = (saved("R2_ACCESS_KEY"), saved("R2_SECRET_KEY")) {
        if saved("R2_BUCKET").is_some_and(|saved| saved == bucket)
            && request("GET", &format!("accounts/{account}/tokens/{access}"), None).is_ok()
        {
            return Ok((access.clone(), secret.clone()));
        }
    }
    let token_name = format!("{bucket} key");
    let tokens = request(
        "GET",
        &format!("accounts/{account}/tokens?per_page=100"),
        None,
    )?;
    let existing = tokens
        .as_array()
        .context("invalid token list")?
        .iter()
        .find(|token| token["name"] == token_name.as_str())
        .and_then(|token| token["id"].as_str())
        .map(str::to_owned);
    let (id, value) = match existing {
        Some(id) => {
            let value = request(
                "PUT",
                &format!("accounts/{account}/tokens/{id}/value"),
                Some(json!({})),
            )?;
            let value = value
                .as_str()
                .context("Cloudflare returned the bucket key without its value")?
                .to_owned();
            (id, value)
        }
        None => {
            let groups = request(
                "GET",
                &format!("accounts/{account}/tokens/permission_groups"),
                None,
            )?;
            let permission = groups
                .as_array()
                .context("invalid permission groups")?
                .iter()
                .find(|group| group["name"] == R2_WRITE)
                .and_then(|group| group["id"].as_str())
                .with_context(|| format!("Cloudflare has no {R2_WRITE:?} permission group"))?
                .to_owned();
            let mut resources = serde_json::Map::new();
            resources.insert(
                format!("com.cloudflare.edge.r2.bucket.{account}_default_{bucket}"),
                json!("*"),
            );
            let created = request(
                "POST",
                &format!("accounts/{account}/tokens"),
                Some(json!({
                    "name": token_name,
                    "policies": [{
                        "effect": "allow",
                        "resources": resources,
                        "permission_groups": [{ "id": permission }]
                    }]
                })),
            )?;
            match (created["id"].as_str(), created["value"].as_str()) {
                (Some(id), Some(value)) => (id.to_owned(), value.to_owned()),
                _ => bail!("Cloudflare returned the bucket key without its value"),
            }
        }
    };
    Ok((id, format!("{:x}", Sha256::digest(value.as_bytes()))))
}

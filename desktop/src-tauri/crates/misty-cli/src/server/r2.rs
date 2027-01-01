use super::*;

const ALLOWED_ORIGINS: [&str; 7] = [
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
    "http://localhost:5173",
    "http://127.0.0.1:5173",
    "http://localhost:5174",
    "http://127.0.0.1:5174",
];

pub fn configure_r2_cors(workspace: &Workspace, apply: bool) -> Result<()> {
    let bucket = required_environment("R2_BUCKET")?;
    let policy = json!({
        "rules": [{
            "allowed": {
                "origins": ALLOWED_ORIGINS,
                "methods": ["GET", "HEAD", "PUT"],
                "headers": [
                    "content-type",
                    "x-amz-checksum-sha256",
                    "x-amz-meta-misty-library-sha256"
                ]
            },
            "exposeHeaders": ["etag", "x-amz-checksum-sha256"],
            "maxAgeSeconds": 3600
        }]
    });
    if !apply {
        println!("{}", serde_json::to_string_pretty(&policy)?);
        println!("Dry run only. Pass --apply to update bucket {bucket}.");
        return Ok(());
    }
    crate::cloudflare::set_r2_cors(workspace, &bucket, &policy)
}

pub fn refused(path: &str) -> Option<&'static str> {
    let lower = path.to_lowercase().replace('\\', "/");
    let parts: Vec<&str> = lower.split('/').collect();
    let name = *parts.last().unwrap_or(&"");
    let dir_named = |names: &[&str]| {
        parts[..parts.len().saturating_sub(1)]
            .iter()
            .any(|part| names.contains(part))
    };
    if name == ".env"
        || (name.starts_with(".env.") && !name.ends_with(".example") && !name.ends_with(".sample"))
    {
        return Some("a secrets file");
    }
    if [".pem", ".key", ".p12", ".pfx", ".keystore", ".jks"]
        .iter()
        .any(|ext| name.ends_with(ext))
        || [
            "id_rsa",
            "id_ed25519",
            "id_ecdsa",
            "credentials.json",
            ".npmrc",
            ".pypirc",
            ".netrc",
        ]
        .contains(&name)
    {
        return Some("a key or credentials file");
    }
    if dir_named(&[
        "node_modules",
        ".venv",
        "venv",
        "__pycache__",
        "vendor",
        ".gradle",
        "pods",
    ]) {
        return Some("installed dependencies");
    }
    if dir_named(&[
        "target",
        "dist",
        "build",
        ".next",
        "out",
        ".turbo",
        "coverage",
        "deriveddata",
    ]) {
        return Some("build output");
    }
    if name == ".ds_store" || name == "thumbs.db" {
        return Some("a system file");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_dependencies_builds_and_system_files_never_upload() {
        for path in [
            ".env",
            "app/.env.local",
            "certs/server.pem",
            "node_modules/x/index.js",
            "venv/lib/a.py",
            "dist/app.js",
            "a/.DS_Store",
            "id_ed25519",
            "deck\\.env",
        ] {
            assert!(refused(path).is_some(), "{path}");
        }
        for path in [
            "report.pdf",
            "art/logo.png",
            ".env.example",
            "README.md",
            "docs/build-notes.md",
            "targets.csv",
        ] {
            assert!(refused(path).is_none(), "{path}");
        }
    }
}

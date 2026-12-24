//! Which files Misty never sends to an outside model. The page follows the same names in
//! `secret_files.ts`, and both are tested against `secret_file_cases.json`; this side decides.

const SECRET_NAMES: &[&str] = &[
    ".flaskenv",
    ".npmrc",
    ".yarnrc.yml",
    ".netrc",
    "_netrc",
    ".pypirc",
    ".htpasswd",
    ".pgpass",
    "pgpass.conf",
    ".my.cnf",
    ".mylogin.cnf",
    ".dockercfg",
    ".boto",
    ".s3cfg",
    ".vault-token",
    ".vault_pass",
    ".terraformrc",
    "terraform.rc",
    "auth.json",
    "kubeconfig",
    "local.settings.json",
    "google-services.json",
    "googleservice-info.plist",
    "keystore.properties",
    "wp-config.php",
    "misty.db",
];

const SECRET_STARTS: &[&str] = &[
    ".env",
    ".dev.vars",
    ".secrets",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
];

const SECRET_ENDS: &[&str] = &[
    ".env",
    ".pem",
    ".key",
    ".p8",
    ".p12",
    ".pfx",
    ".ppk",
    ".jks",
    ".keystore",
    ".kdb",
    ".kdbx",
    ".gpg",
    ".pgp",
    ".ovpn",
    ".secret",
    ".secrets",
    ".kubeconfig",
    ".tfvars",
    ".tfvars.json",
];

const SECRET_PARTS: &[&str] = &[
    "credential",
    "private_key",
    "private-key",
    "firebase-adminsdk",
    ".tfstate",
];

/// Words that mark a settings or data file as secret, though not a source file.
const SECRET_WORDS: &[&str] = &[
    "secret",
    "service-account",
    "service_account",
    "serviceaccount",
    "password",
    "passwd",
    "api_key",
    "api-key",
    "apikey",
    "access_token",
    "accesstoken",
];

const DATA_ENDS: &[&str] = &[
    "json",
    "jsonc",
    "json5",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "config",
    "properties",
    "plist",
    "xml",
    "txt",
    "csv",
    "db",
    "sqlite",
];

const SECRET_FOLDERS: &[&str] = &[".ssh", ".aws", ".gnupg", ".azure", ".kube", ".docker"];
const COPY_ENDS: &[&str] = &[
    ".bak", ".backup", ".old", ".orig", ".save", ".copy", ".swp", "~",
];

fn is_data_file(name: &str) -> bool {
    match name.rfind('.') {
        None | Some(0) => true,
        Some(dot) => DATA_ENDS.contains(&&name[dot + 1..]),
    }
}

fn is_secret_name(name: &str) -> bool {
    SECRET_NAMES.contains(&name)
        || SECRET_STARTS.iter().any(|start| name.starts_with(start))
        || SECRET_ENDS.iter().any(|end| name.ends_with(end))
        || SECRET_PARTS.iter().any(|part| name.contains(part))
        || (is_data_file(name) && SECRET_WORDS.iter().any(|word| name.contains(word)))
}

pub fn in_secret_folder(folders: &[&str]) -> bool {
    folders.iter().any(|folder| SECRET_FOLDERS.contains(folder))
        || folders.windows(2).any(|pair| pair == [".config", "gcloud"])
}

/// Whether a file commonly holds secrets, by its name and the folders it is in.
pub fn is_sensitive_code_path(file_path: &str) -> bool {
    let path = file_path.to_lowercase();
    let mut parts: Vec<&str> = path
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect();
    let mut name = parts.pop().unwrap_or_default().trim_end_matches([' ', '.']);
    if in_secret_folder(&parts) {
        return true;
    }
    if parts.iter().any(|it| matches!(*it, "secrets" | ".secrets")) && is_data_file(name) {
        return true;
    }
    loop {
        if is_secret_name(name) {
            return true;
        }
        match COPY_ENDS
            .iter()
            .find_map(|end| name.strip_suffix(end).filter(|rest| !rest.is_empty()))
        {
            Some(rest) => name = rest,
            None => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Cases {
        secret: Vec<String>,
        ordinary: Vec<String>,
    }

    #[test]
    fn follows_the_same_list_as_the_page() {
        let cases: Cases = serde_json::from_str(include_str!(
            "../../../../packages/work/src/project/secret_file_cases.json"
        ))
        .unwrap();
        for path in cases.secret {
            assert!(is_sensitive_code_path(&path), "{path} must stay here");
        }
        for path in cases.ordinary {
            assert!(!is_sensitive_code_path(&path), "{path} is an ordinary file");
        }
    }
}

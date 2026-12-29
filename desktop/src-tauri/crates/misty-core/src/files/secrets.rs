use std::{
    path::{Component, Path, PathBuf},
    sync::LazyLock,
};

pub fn is_secret_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == ".env"
        || lower.starts_with(".env.")
        || lower.ends_with(".env")
        || matches!(
            lower.as_str(),
            "id_rsa"
                | "id_dsa"
                | "id_ecdsa"
                | "id_ed25519"
                | "credentials"
                | ".netrc"
                | ".npmrc"
                | ".pypirc"
        )
        || [".pem", ".key", ".p12", ".pfx", ".keystore"]
            .iter()
            .any(|end| lower.ends_with(end))
}

pub fn is_secret_folder(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".ssh" | ".aws" | ".gnupg" | ".kube" | ".docker"
    )
}

/// Where programs keep the person signed in, as a folder's name and the name in it.
const SIGN_INS: [(&str, &str); 7] = [
    (".codex", "auth.json"),
    (".claude", ".credentials.json"),
    (".grok", "auth.json"),
    (".gemini", "oauth_creds.json"),
    (".config", "gh"),
    (".config", "gcloud"),
    (".config", "op"),
];

fn is_sign_in(parts: &[&str]) -> bool {
    parts.windows(2).any(|pair| {
        SIGN_INS.iter().any(|(folder, name)| {
            pair[0].eq_ignore_ascii_case(folder) && pair[1].eq_ignore_ascii_case(name)
        })
    })
}

static BROWSERS: LazyLock<Vec<PathBuf>> = LazyLock::new(browser_profiles);

/// Where the browsers on this computer keep cookies, passwords and history.
pub fn browser_profiles() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let under = |root: PathBuf, names: &[&str]| -> Vec<PathBuf> {
        names.iter().map(|name| root.join(name)).collect()
    };
    if cfg!(target_os = "macos") {
        let mut places = under(
            home.join("Library/Application Support"),
            &[
                "Google/Chrome",
                "Arc",
                "BraveSoftware",
                "Microsoft Edge",
                "Chromium",
                "Vivaldi",
                "com.operasoftware.Opera",
                "Firefox",
                "zen",
            ],
        );
        places.extend(under(
            home.join("Library"),
            &["Safari", "Cookies", "Containers/com.apple.Safari"],
        ));
        return places;
    }
    if cfg!(windows) {
        let local = dirs::data_local_dir().unwrap_or_else(|| home.join("AppData/Local"));
        let mut places = under(
            local,
            &[
                "Google/Chrome/User Data",
                "Packages/TheBrowserCompany.Arc_ttt1ap7aakyb4",
                "BraveSoftware/Brave-Browser/User Data",
                "Microsoft/Edge/User Data",
                "Chromium/User Data",
                "Vivaldi/User Data",
            ],
        );
        let roaming = dirs::data_dir().unwrap_or_else(|| home.join("AppData/Roaming"));
        places.extend(under(roaming, &["Mozilla/Firefox", "Opera Software"]));
        return places;
    }
    let config = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
    let mut places = under(
        config,
        &[
            "google-chrome",
            "BraveSoftware",
            "microsoft-edge",
            "chromium",
            "vivaldi",
            "opera",
        ],
    );
    places.push(home.join(".mozilla/firefox"));
    places
}

fn in_a_browser(path: &Path) -> bool {
    path.is_absolute()
        && BROWSERS
            .iter()
            .any(|profile| crate::files::disk::under(path, profile))
}

pub fn closed_to_agents(relative: &Path) -> bool {
    let parts: Vec<_> = relative
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    let Some((file, folders)) = parts.split_last() else {
        return false;
    };
    in_a_browser(relative)
        || is_sign_in(&parts)
        || is_secret_file(file)
        || is_secret_folder(file)
        || file.eq_ignore_ascii_case(".git")
        || folders
            .iter()
            .any(|folder| is_secret_folder(folder) || folder.eq_ignore_ascii_case(".git"))
}

#[cfg(test)]
mod tests {
    use super::{browser_profiles, closed_to_agents};
    use std::path::Path;

    #[test]
    fn closes_secrets_at_any_depth_and_in_any_case() {
        for path in [
            ".env",
            "app/.env.local",
            ".ENV",
            "id_rsa",
            "keys/SERVER.PEM",
            ".ssh/config",
            "a/.Aws/credentials",
            ".git/config",
            "repo/.git/hooks/pre-commit",
            "agents.env",
            "copies/PROD.ENV",
            "/home/ana/.codex/auth.json",
            ".config/GH/hosts.yml",
        ] {
            assert!(closed_to_agents(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn closes_browser_profiles_wherever_the_person_opened_a_folder_around_them() {
        for profile in browser_profiles() {
            assert!(closed_to_agents(&profile.join("Default/Cookies")));
        }
        let home = dirs::home_dir().unwrap();
        assert!(!closed_to_agents(&home.join("Documents/a.txt")));
    }

    #[test]
    fn leaves_ordinary_files_alone() {
        for path in [
            "notes.md",
            "environment.txt",
            "docs/keys.txt",
            "gitignore",
            ".gitignore",
            ".codex/config.toml",
            "app/auth.json",
        ] {
            assert!(!closed_to_agents(Path::new(path)), "{path}");
        }
    }
}

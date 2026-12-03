use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Permission {
    #[serde(rename = "files")]
    Files,
    #[serde(rename = "chat.post")]
    ChatPost,
    #[serde(rename = "rooms")]
    Rooms,
    #[serde(rename = "members")]
    Members,
    #[serde(rename = "calls")]
    Calls,
    #[serde(rename = "agents")]
    Agents,
    #[serde(rename = "local")]
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum McpKind {
    Frame,
    #[serde(alias = "program")]
    Binary,
    #[serde(alias = "adapter")]
    Integration,
    #[serde(rename = "mcp-apps")]
    McpApps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Macos,
    Windows,
    Linux,
}

impl Platform {
    pub fn current() -> Option<Self> {
        if cfg!(target_os = "macos") {
            Some(Self::Macos)
        } else if cfg!(target_os = "windows") {
            Some(Self::Windows)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkHost {
    pub host: String,
    #[serde(default)]
    pub paid: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalServer {
    pub name: String,
    pub port: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CollabKind {
    Room,
    #[serde(alias = "adapter")]
    Integration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Tools,
    Text,
    Canvas,
    Scene,
    Image,
    Timeline,
    Pages,
    Table,
    Notebook,
    Records,
    Map,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub logo: String,
    pub entry: String,
    #[serde(default)]
    pub opens: Vec<String>,
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub category: Option<Category>,
    #[serde(default)]
    pub mcp: Option<McpKind>,
    #[serde(default)]
    pub webview: bool,
    #[serde(default)]
    pub own_origin: bool,
    #[serde(default)]
    pub inline_scripts: bool,
    #[serde(default)]
    pub eval_scripts: bool,
    #[serde(default)]
    pub shim: bool,
    /// The app's open-source license, as an SPDX expression.
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub platforms: Vec<Platform>,
    #[serde(default)]
    pub network: Vec<NetworkHost>,
    #[serde(default)]
    pub local_server: Option<LocalServer>,
    #[serde(default)]
    pub collab: Option<CollabKind>,
    #[serde(default, alias = "adapter")]
    pub integration: Option<String>,
    #[serde(default)]
    pub brief: Option<String>,
    #[serde(default)]
    pub tools: Vec<serde_json::Value>,
}

const MAX_MANIFEST_NAME: usize = 64;
const MAX_OPENS: usize = 64;
const MAX_HOSTS: usize = 32;

pub fn valid_host(host: &str) -> bool {
    let name = host.strip_prefix("*.").unwrap_or(host);
    let labels: Vec<&str> = name.split('.').collect();
    name.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        && !labels
            .last()
            .is_some_and(|tld| tld.bytes().all(|b| b.is_ascii_digit()))
}

pub fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (2..=63).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

pub fn valid_version(version: &str) -> bool {
    let bytes = version.as_bytes();
    (1..=64).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
}

pub fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.contains(['\\', ':', '\0'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

impl AppManifest {
    pub fn runs_here(&self) -> bool {
        self.platforms.is_empty()
            || Platform::current().is_some_and(|here| self.platforms.contains(&here))
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let manifest: Self = serde_json::from_slice(bytes)
            .map_err(|error| format!("misty-app.json is not valid: {error}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    fn validate(&self) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err("The app's id must be lowercase letters, digits and hyphens.".into());
        }
        if !valid_version(&self.version) {
            return Err("The app's version isn't one a folder can be named.".into());
        }
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_MANIFEST_NAME {
            return Err("The app needs a name of up to 64 characters.".into());
        }
        if !safe_relative(&self.entry) || !self.entry.ends_with(".html") {
            return Err("The app's entry must be an html file inside the bundle.".into());
        }
        if !safe_relative(&self.logo)
            || ![".svg", ".png", ".webp"]
                .iter()
                .any(|extension| self.logo.ends_with(extension))
        {
            return Err(
                "The app's logo must be an svg, png or webp file inside the bundle.".into(),
            );
        }
        if self.opens.len() > MAX_OPENS
            || self
                .opens
                .iter()
                .any(|kind| kind.is_empty() || kind.len() > 100)
        {
            return Err("The app lists too many kinds of file, or an empty one.".into());
        }
        let mut seen = HashSet::new();
        if !self
            .permissions
            .iter()
            .all(|permission| seen.insert(*permission))
        {
            return Err("The app lists a permission twice.".into());
        }
        if self.network.len() > MAX_HOSTS
            || !self.network.iter().all(|entry| valid_host(&entry.host))
        {
            return Err(
                "The app's network lists too many hosts, or one that isn't a host name.".into(),
            );
        }
        match (&self.local_server, self.permissions.contains(&Permission::Local)) {
            (Some(server), true)
                if server.port >= 1024
                    && !server.name.trim().is_empty()
                    && server.name.chars().count() <= MAX_MANIFEST_NAME => {}
            (None, false) => {}
            _ => {
                return Err("An app that reaches a server on this computer asks for `local` and names the server and its port, 1024 or above.".into())
            }
        }
        if self
            .license
            .as_deref()
            .is_some_and(|license| license.trim().is_empty() || license.len() > 100)
        {
            return Err("The app's license isn't one Misty can read.".into());
        }
        match (self.mcp, &self.integration) {
            (Some(McpKind::Integration), Some(path))
                if safe_relative(path)
                    && path.ends_with(".js")
                    && path.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-')) => {}
            (Some(McpKind::Integration), _) => {
                return Err("An app whose tools come from an integration names its script, a .js file in the bundle.".into())
            }
            (_, Some(_)) => return Err("Only an app with `mcp: integration` names an integration.".into()),
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(extra: &str) -> String {
        format!(
            r#"{{"id":"photocraft","name":"PhotoCraft","version":"1.2.0","logo":"logo.svg","entry":"index.html","permissions":["files","chat.post"]{extra}}}"#
        )
    }

    #[test]
    fn a_manifest_parses_with_its_defaults() {
        let manifest = AppManifest::parse(json("").as_bytes()).unwrap();
        assert_eq!(
            manifest.permissions,
            vec![Permission::Files, Permission::ChatPost]
        );
        assert!(manifest.opens.is_empty() && manifest.mcp.is_none() && !manifest.webview);
        let full = AppManifest::parse(
            json(r#","opens":["image/*",".psd"],"mcp":"binary","webview":true"#).as_bytes(),
        )
        .unwrap();
        assert_eq!(full.mcp, Some(McpKind::Binary));
        assert!(full.webview);
    }

    #[test]
    fn a_manifest_that_could_escape_its_folder_or_ask_for_too_much_is_refused() {
        for bad in [
            json(r#","extra":1"#),
            json("").replace("photocraft", "Photo Craft"),
            json("").replace("1.2.0", "../1"),
            json("").replace("index.html", "../index.html"),
            json("").replace("index.html", "/index.html"),
            json("").replace("index.html", "index.js"),
            json("").replace("logo.svg", "logo.gif"),
            json("").replace(r#""files","chat.post""#, r#""files","files""#),
            json("").replace(r#""files""#, r#""root""#),
        ] {
            assert!(AppManifest::parse(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn hosts_platforms_and_integrations_are_checked() {
        let manifest = AppManifest::parse(
            json(r#","license":"MIT","platforms":["macos","linux"],"network":[{"host":"api.example.com","paid":true},{"host":"*.cdn.example.org"}],"collab":"room","category":"canvas","mcp":"integration","integration":"misty/integration.js""#)
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(manifest.platforms, vec![Platform::Macos, Platform::Linux]);
        assert!(manifest.network[0].paid && !manifest.network[1].paid);
        assert_eq!(manifest.collab, Some(CollabKind::Room));
        assert_eq!(manifest.mcp, Some(McpKind::Integration));
        assert_eq!(manifest.category, Some(Category::Canvas));
        let older =
            AppManifest::parse(json(r#","mcp":"adapter","adapter":"misty/adapter.js""#).as_bytes())
                .unwrap();
        assert_eq!(older.mcp, Some(McpKind::Integration));
        assert_eq!(older.integration.as_deref(), Some("misty/adapter.js"));
        assert_eq!(
            AppManifest::parse(json(r#","mcp":"mcp-apps""#).as_bytes())
                .unwrap()
                .mcp,
            Some(McpKind::McpApps)
        );
        assert_eq!(
            AppManifest::parse(json(r#","mcp":"program""#).as_bytes())
                .unwrap()
                .mcp,
            Some(McpKind::Binary)
        );
        for bad in [
            json(r#","network":[{"host":"https://api.example.com"}]"#),
            json(r#","network":[{"host":"localhost"}]"#),
            json(r#","network":[{"host":"10.0.0.1"}]"#),
            json(r#","mcp":"integration""#),
            json(r#","mcp":"integration","integration":"../x.js""#),
            json(r#","mcp":"integration","integration":"a\"onload=x.js""#),
            json(r#","integration":"a.js""#),
            json(r#","category":"spreadsheet""#),
            json(r#","platforms":["amiga"]"#),
        ] {
            assert!(AppManifest::parse(bad.as_bytes()).is_err(), "{bad}");
        }
        assert!(
            valid_host("example.com") && valid_host("*.example.com") && !valid_host("ex ample.com")
        );
    }

    #[test]
    fn ids_versions_and_paths_are_checked() {
        assert!(valid_id("docs") && valid_id("photo-craft2"));
        assert!(!valid_id("a") && !valid_id("1docs") && !valid_id("Docs") && !valid_id("do cs"));
        assert!(valid_version("1.0.0") && valid_version("2027.1-beta+7"));
        assert!(!valid_version("") && !valid_version(".hidden") && !valid_version("a/b"));
        assert!(safe_relative("a/b.js") && !safe_relative("a//b") && !safe_relative("a/../b"));
        assert!(!safe_relative("C:/x") && !safe_relative("a\\b") && !safe_relative(""));
    }

    #[test]
    fn a_server_on_this_computer_is_named_and_asked_for_together() {
        let local = |permissions: &str, server: &str| {
            json(server).replace(r#""permissions":["files","chat.post"]"#, permissions)
        };
        let manifest = AppManifest::parse(
            local(
                r#""permissions":["local"]"#,
                r#","local_server":{"name":"Tsunagu","port":6007}"#,
            )
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(manifest.local_server.map(|server| server.port), Some(6007));
        for bad in [
            local(r#""permissions":["local"]"#, ""),
            local(
                r#""permissions":[]"#,
                r#","local_server":{"name":"Tsunagu","port":6007}"#,
            ),
            local(
                r#""permissions":["local"]"#,
                r#","local_server":{"name":"Tsunagu","port":80}"#,
            ),
            local(
                r#""permissions":["local"]"#,
                r#","local_server":{"name":" ","port":6007}"#,
            ),
            local(
                r#""permissions":["local"]"#,
                r#","local_server":{"name":"Tsunagu","port":6007,"host":"10.0.0.1"}"#,
            ),
        ] {
            assert!(AppManifest::parse(bad.as_bytes()).is_err(), "{bad}");
        }
    }
}

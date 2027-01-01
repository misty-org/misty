use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde_json::Value;

use misty_agents::starts::run_control::run_taint::{
    mark, note_outside, FROM_OUTSIDE, NAME_PREFIX, PRIVATE,
};
use misty_core::storage::store::Store;

const PAGE: &str = "page";

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Taint {
    pub(crate) private_read: bool,
    /// The run read words that someone else may have written.
    pub(crate) page_read: bool,
    /// Where the outside text that was read in the app came from, by the name the owner sees.
    pub(crate) outside: Vec<String>,
}

fn domain_and_action<'a>(name: &'a str, input: &'a Value) -> Option<(&'a str, &'a str)> {
    if let Some(domain) = name.strip_prefix("app.misty.") {
        return Some((domain, super::tool_policy::action_of(input)));
    }
    name.split_once('.')
}

fn is_bot_signed_in_browser_read(name: &str, input: &Value) -> bool {
    let browser_read = matches!(
        name,
        "browser.snapshot"
            | "browser.read"
            | "browser.open"
            | "browser.find"
            | "browser.extract"
            | "browser.inspect"
            | "browser.visual"
            | "browser.console"
            | "browser.network"
            | "browser.get"
            | "browser.is"
            | "browser.scroll_to"
            | "browser.back"
            | "browser.forward"
            | "browser.reload"
            | "browser.storage"
            | "browser.downloads.list"
            | "browser.downloads_list"
            | "browser.navigate"
            | "browser.run"
            | "screen.open"
    ) || (name == "app.misty.browser"
        && super::tool_policy::action_safety_for_input(
            "browser",
            super::tool_policy::action_of(input),
            input,
        ) == misty_agents::tools::ActionSafety::Read);
    if !browser_read {
        return false;
    }
    input["mode"].as_str() == Some("my_sites")
        || input["signedIn"].as_bool() == Some(true)
        || input["profileId"]
            .as_str()
            .is_some_and(|p| p.starts_with(misty_cef::profile::BOT_PREFIX))
        || (input["botId"]
            .as_str()
            .is_some_and(|id| !id.trim().is_empty())
            && input["mode"].as_str() != Some("open_web"))
}

/// Spaces, memory and the person's other pages are read in the background program, which answers with what was read.
pub(crate) fn reads_private(name: &str, input: &Value) -> bool {
    if is_bot_signed_in_browser_read(name, input) {
        return true;
    }
    if matches!(
        name,
        "folder.read" | "shell.run" | "artifacts.list" | "artifacts.read"
    ) {
        return true;
    }
    if name.starts_with("files.") && !matches!(name, "files.write" | "files.create_folder") {
        return true;
    }
    domain_and_action(name, input)
        .and_then(|(domain, action)| misty_agents::tools::lookup(domain, action))
        .is_some_and(|spec| {
            spec.effective_safety(input) == misty_agents::tools::ActionSafety::Read
                && spec.read_sensitivity == misty_agents::tools::ReadSensitivity::Private
        })
}

pub(crate) fn reads_from_outside(name: &str, input: &Value) -> bool {
    if reads_page(name) || name == "artifacts.read" {
        return true;
    }
    let Some((domain, action)) = domain_and_action(name, input) else {
        return false;
    };
    misty_agents::tools::lookup(domain, action)
        .is_some_and(|spec| spec.read_sensitivity == misty_agents::tools::ReadSensitivity::Outside)
        || matches!(
            (domain, action),
            ("forge", "issue_list" | "issue_get" | "pr_list" | "pr_get") | ("browser", _)
        )
}

/// What the owner is told outside text came from. `site` is the page a browser tool worked on.
fn outside_name(name: &str, input: &Value, site: &str) -> String {
    if !site.is_empty() {
        return site.to_owned();
    }
    let address = input["url"].as_str().unwrap_or("");
    if let Some(host) = url::Url::parse(address.trim())
        .ok()
        .as_ref()
        .and_then(host_of)
    {
        return host;
    }
    if name.starts_with("app.misty.forge") {
        "the project's issues and pull requests"
    } else if name.starts_with("artifacts.") {
        "a Library file"
    } else {
        "a website"
    }
    .to_owned()
}

pub(crate) fn reads_page(name: &str) -> bool {
    matches!(
        name,
        "browser.snapshot"
            | "browser.read"
            | "browser.open"
            | "browser.search"
            | "browser.console"
            | "browser.network"
            | "browser.storage"
            | "browser.verify"
            | "browser.page_tools"
            | "browser.find"
            | "browser.extract"
            | "browser.inspect"
            | "browser.visual"
            | "browser.navigate"
            | "browser.steps"
            | "browser.fill_form"
            | "browser.skill"
            | "browser.act"
            | "browser.run"
            | "browser.workspace.visual"
            | "screen.open"
            | "web.fetch"
            | "web.search"
    )
}

fn host_of(url: &url::Url) -> Option<String> {
    url.host_str()
        .map(|host| host.trim_end_matches('.').to_ascii_lowercase())
}

const REFUSED_V4: [(Ipv4Addr, u32); 14] = [
    (Ipv4Addr::new(0, 0, 0, 0), 8),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(192, 0, 2, 0), 24),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(198, 51, 100, 0), 24),
    (Ipv4Addr::new(203, 0, 113, 0), 24),
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
];

const REFUSED_V6: [(Ipv6Addr, u32); 9] = [
    (Ipv6Addr::new(0, 0, 0, 0, 0, 0, 0, 0), 96),
    (Ipv6Addr::new(0x64, 0xff9b, 0, 0, 0, 0, 0, 0), 96),
    (Ipv6Addr::new(0x64, 0xff9b, 1, 0, 0, 0, 0, 0), 48),
    (Ipv6Addr::new(0xfec0, 0, 0, 0, 0, 0, 0, 0), 10),
    (Ipv6Addr::new(0x2002, 0, 0, 0, 0, 0, 0, 0), 16),
    (Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 0), 7),
    (Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 0), 10),
    (Ipv6Addr::new(0xff00, 0, 0, 0, 0, 0, 0, 0), 8),
    (Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0), 32),
];

fn in_v4(address: Ipv4Addr, network: Ipv4Addr, prefix: u32) -> bool {
    u32::from(address) >> (32 - prefix) == u32::from(network) >> (32 - prefix)
}

fn in_v6(address: Ipv6Addr, network: Ipv6Addr, prefix: u32) -> bool {
    u128::from(address) >> (128 - prefix) == u128::from(network) >> (128 - prefix)
}

fn is_public_ip(address: IpAddr) -> bool {
    let v4 = |address: Ipv4Addr| {
        !REFUSED_V4
            .iter()
            .any(|(network, prefix)| in_v4(address, *network, *prefix))
    };
    match address {
        IpAddr::V4(address) => v4(address),
        IpAddr::V6(address) => match address.to_ipv4_mapped() {
            Some(mapped) => v4(mapped),
            None => !REFUSED_V6
                .iter()
                .any(|(network, prefix)| in_v6(address, *network, *prefix)),
        },
    }
}

pub(crate) fn private_host(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = host_of(&url)?;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(address) = bare.parse::<IpAddr>() {
        return (!is_public_ip(address)).then(|| host.clone());
    }
    let local = !host.contains('.')
        || [
            ".local",
            ".localhost",
            ".lan",
            ".home",
            ".internal",
            ".intranet",
            ".corp",
            ".home.arpa",
            ".test",
        ]
        .iter()
        .any(|suffix| host.ends_with(suffix));
    local.then_some(host)
}

pub(crate) fn note_call(store: &Store, family: &[String], name: &str, input: &Value, site: &str) {
    if reads_private(name, input) {
        let _ = mark(store, family, PRIVATE);
    }
    if reads_from_outside(name, input) {
        note_outside(store, family, &outside_name(name, input, site));
    }
}

pub(crate) fn load(store: &Store, family: &[String]) -> Taint {
    let read = || -> rusqlite::Result<Taint> {
        let connection = store.connect()?;
        let mut statement =
            connection.prepare("SELECT kind FROM agent_run_taint WHERE run_id = ?1")?;
        let mut taint = Taint::default();
        for run in family {
            for kind in statement.query_map([run], |row| row.get::<_, String>(0))? {
                let kind = kind?;
                match kind.as_str() {
                    PRIVATE => taint.private_read = true,
                    PAGE | FROM_OUTSIDE => taint.page_read = true,
                    other => {
                        if let Some(name) = other.strip_prefix(NAME_PREFIX) {
                            let name = name.to_owned();
                            if !taint.outside.contains(&name) {
                                taint.outside.push(name);
                            }
                        }
                    }
                }
            }
        }
        Ok(taint)
    };
    read().unwrap_or(Taint {
        private_read: true,
        page_read: true,
        ..Taint::default()
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_files_tools_answer_is_private() {
        for name in ["files.read", "files.grep", "files.list", "files.history"] {
            assert!(reads_private(name, &json!({})), "{name}");
        }
        assert!(!reads_private("files.write", &json!({})));
    }

    #[test]
    fn what_counts_as_a_private_and_outside_read() {
        for name in ["folder.read", "files.read", "shell.run", "artifacts.read"] {
            assert!(reads_private(name, &json!({})), "{name}");
        }
        assert!(reads_private(
            "browser.read",
            &json!({ "mode": "my_sites", "botId": "bot_1" })
        ));
        assert!(reads_private(
            "browser.snapshot",
            &json!({ "profileId": "private-bot-study" })
        ));
        assert!(!reads_private(
            "browser.snapshot",
            &json!({ "mode": "open_web" })
        ));
        for name in [
            "web.fetch",
            "web.search",
            "browser.snapshot",
            "browser.navigate",
        ] {
            assert!(!reads_private(name, &json!({})), "{name}");
            assert!(reads_from_outside(name, &json!({})), "{name}");
        }
        // Anyone can write in a project's issues and pull requests.
        assert!(reads_from_outside(
            "app.misty.forge",
            &json!({ "action": "pr_get" })
        ));
        assert!(!reads_from_outside(
            "app.misty.worktree",
            &json!({ "action": "list" })
        ));
    }

    #[test]
    fn outside_text_is_named_for_the_owner() {
        let named = |name: &str, input: Value, site: &str| outside_name(name, &input, site);
        assert_eq!(
            named("browser.snapshot", json!({ "scopeId": "s" }), "example.com"),
            "example.com"
        );
        assert_eq!(
            named("web.fetch", json!({ "url": "https://News.example/a" }), ""),
            "news.example"
        );
        assert_eq!(
            named("web.search", json!({ "query": "x" }), ""),
            "a website"
        );
        assert_eq!(
            named("app.misty.forge", json!({ "action": "issue_get" }), ""),
            "the project's issues and pull requests"
        );
    }

    #[test]
    fn it_lasts_in_the_database_and_reaches_the_family() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::at(directory.path().join("misty.db"));
        let family = ["child".to_owned(), "parent".to_owned()];
        assert_eq!(load(&store, &family), Taint::default());
        note_call(&store, &family, "folder.read", &json!({}), "");
        note_call(
            &store,
            &["child".to_owned()],
            "web.fetch",
            &json!({ "url": "https://news.example/a" }),
            "",
        );
        let parent = load(&store, &["parent".to_owned()]);
        assert!(parent.private_read && !parent.page_read);
        assert!(parent.outside.is_empty());
        let child = load(&store, &["child".to_owned()]);
        assert!(child.page_read);
        assert_eq!(child.outside, ["news.example"]);
        assert_eq!(load(&store, &["other".to_owned()]), Taint::default());
    }

    #[test]
    fn private_hosts_are_named() {
        assert_eq!(
            private_host("http://192.168.1.1/x").as_deref(),
            Some("192.168.1.1")
        );
        assert_eq!(
            private_host("http://localhost:3000/").as_deref(),
            Some("localhost")
        );
        assert_eq!(private_host("http://[::1]/").as_deref(), Some("[::1]"));
        assert_eq!(private_host("http://nas/").as_deref(), Some("nas"));
        assert_eq!(private_host("https://example.com/"), None);
        assert_eq!(private_host("https://8.8.8.8/"), None);
        assert_eq!(private_host("about:blank"), None);
    }
}

//! The addresses a job may open on the open web: those it has seen on a page, and search engines. An
//! address the agent makes up could carry what it read to a stranger, so it isn't opened.

use misty_cef::bot_network_lock::DEFAULT_SEARCH_ENGINE_HOSTS;
use url::Url;

use super::{pages, JobKey, Step};
use crate::browser::agent_pages::page::AgentPage;

const MOST_LINKS: usize = 3_000;
const LINKS_ON_PAGE: &str = r#"
return JSON.stringify([...document.querySelectorAll("a[href]")].slice(0, 1500).map((link) => link.href).filter((address) => /^https?:/i.test(address)));
"#;

/// Keeps the addresses the page links to. Only a Bot that may use the open web needs them.
pub(super) async fn remember(step: &Step, view: &AgentPage) {
    if !step.open_web {
        return;
    }
    let Ok(found) = view.beside(None, LINKS_ON_PAGE.to_owned()).await else {
        return;
    };
    let found: Vec<String> = serde_json::from_str(&found).unwrap_or_default();
    note(&step.job(), found.iter().map(String::as_str));
}

pub(super) fn note<'a>(job: &JobKey, found: impl Iterator<Item = &'a str>) {
    let mut pages = pages();
    let Some(seen) = pages.jobs.get_mut(job) else {
        return;
    };
    for link in found.filter_map(|link| Url::parse(link).ok()) {
        for link in [behind(&link), Some(link)].into_iter().flatten() {
            if seen.len() < MOST_LINKS && matches!(link.scheme(), "http" | "https") {
                seen.insert(without_fragment(&link).to_string());
            }
        }
    }
}

/// Whether the job may open this address on the open web.
pub(super) fn may_open(job: &JobKey, url: &Url) -> bool {
    if is_search_engine(url) {
        return true;
    }
    let pages = pages();
    let seen = pages.jobs.get(job);
    seen.is_some_and(|seen| spellings(url).iter().any(|address| seen.contains(address)))
}

pub(in crate::browser) fn is_search_engine(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("").trim_end_matches('.');
    DEFAULT_SEARCH_ENGINE_HOSTS.iter().any(|engine| {
        host == *engine
            || host
                .strip_suffix(*engine)
                .is_some_and(|before| before.ends_with('.'))
    })
}

/// The address a search engine's own link leads to.
pub(super) fn behind(link: &Url) -> Option<Url> {
    if !is_search_engine(link) {
        return None;
    }
    link.query_pairs()
        .filter(|(name, _)| matches!(name.as_ref(), "uddg" | "url" | "q" | "u"))
        .filter(|(_, value)| value.starts_with("https://") || value.starts_with("http://"))
        .find_map(|(_, value)| Url::parse(&value).ok())
}

/// The ways one address is written: sites send visitors from http to https, or to and from "www".
pub(super) fn spellings(url: &Url) -> Vec<String> {
    let url = without_fragment(url);
    let mut found = vec![url.to_string()];
    let host = url.host_str().unwrap_or("").to_owned();
    let bare = host.strip_prefix("www.").unwrap_or(&host);
    let path = url.path().trim_end_matches('/').to_owned();
    for scheme in ["https", "http"] {
        for host in [bare.to_owned(), format!("www.{bare}")] {
            for path in [path.clone(), format!("{path}/")] {
                let mut other = url.clone();
                if other.set_scheme(scheme).is_err() || other.set_host(Some(&host)).is_err() {
                    continue;
                }
                other.set_path(&path);
                let other = other.to_string();
                if !found.contains(&other) {
                    found.push(other);
                }
            }
        }
    }
    found
}

pub(super) fn without_fragment(url: &Url) -> Url {
    let mut url = url.clone();
    url.set_fragment(None);
    url
}

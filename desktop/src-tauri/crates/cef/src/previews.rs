//! Pages of a site running on this computer, opened beside the terminal that runs it.
//!
//! Each one keeps its data in memory and may only show its own site. It never opens another
//! window and never downloads anything.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

const PREFIX: &str = "preview-";

/// Says whether a preview may open an address right now.
type Rule = Arc<dyn Fn(&str) -> bool + Send + Sync>;

static RULES: LazyLock<Mutex<HashMap<String, Rule>>> = LazyLock::new(Mutex::default);

pub fn is(tab_id: &str) -> bool {
    tab_id.starts_with(PREFIX)
}

pub fn guard(tab_id: &str, rule: impl Fn(&str) -> bool + Send + Sync + 'static) {
    if let Ok(mut rules) = RULES.lock() {
        rules.insert(tab_id.to_owned(), Arc::new(rule));
    }
}

pub fn forget(tab_id: &str) {
    if let Ok(mut rules) = RULES.lock() {
        rules.remove(tab_id);
    }
}

/// A preview with no rule opens nothing.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn blocks(tab_id: &str, url: &str) -> bool {
    if !is(tab_id) {
        return false;
    }
    let rule = RULES
        .lock()
        .ok()
        .and_then(|rules| rules.get(tab_id).cloned());
    !rule.is_some_and(|rule| rule(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_opens_only_what_its_rule_allows() {
        let id = "preview-rule-test";
        assert!(blocks(id, "http://localhost:3000/"));
        guard(id, |url| url.starts_with("http://localhost:3000/"));
        assert!(!blocks(id, "http://localhost:3000/a"));
        assert!(blocks(id, "https://example.com/"));
        forget(id);
        assert!(blocks(id, "http://localhost:3000/a"));
        assert!(!blocks("page-1", "https://example.com/"));
    }
}

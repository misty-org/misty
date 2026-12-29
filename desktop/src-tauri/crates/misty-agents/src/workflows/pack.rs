//! The bundled services: what each one can do, its form and the code that calls it.

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

/// One `[name, text]` per line. `:list` and `:form/<type>` are JSON; the rest are JavaScript modules.
static PACKED: &[u8] = include_bytes!("services.pack.gz");

fn entries() -> &'static HashMap<String, String> {
    static ENTRIES: OnceLock<HashMap<String, String>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let mut text = String::new();
        if flate2::read::GzDecoder::new(PACKED)
            .read_to_string(&mut text)
            .is_err()
        {
            return HashMap::new();
        }
        text.lines()
            .filter_map(|line| serde_json::from_str::<(String, String)>(line).ok())
            .collect()
    })
}

pub(crate) fn list() -> &'static str {
    entries().get(":list").map_or("[]", String::as_str)
}

pub(crate) fn form(service: &str) -> Option<&'static str> {
    entries()
        .get(&format!(":form/{service}"))
        .map(String::as_str)
}

pub(crate) fn module(name: &str) -> Option<&'static str> {
    if name.starts_with(':') {
        return None;
    }
    entries().get(name).map(String::as_str)
}

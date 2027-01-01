//! Adds and changes MCP servers in the agent CLIs' own configuration files.

use super::*;

pub fn string_map_to_json(map: BTreeMap<String, String>) -> Value {
    let mut obj = Map::new();
    for (k, v) in map {
        obj.insert(k, Value::String(v));
    }
    Value::Object(obj)
}

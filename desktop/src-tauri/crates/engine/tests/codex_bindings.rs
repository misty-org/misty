#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the generator reads the schema the developer points it at and writes src/codex/protocol.rs"
)]
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

const ROOTS: &[&str] = &[
    "InitializeParams",
    "InitializeResponse",
    "ThreadStartParams",
    "ThreadStartResponse",
    "ThreadResumeParams",
    "ThreadResumeResponse",
    "ThreadForkParams",
    "ThreadForkResponse",
    "ThreadRevertParams",
    "ThreadRevertResponse",
    "ThreadReadParams",
    "ThreadReadResponse",
    "ThreadCompactStartParams",
    "TurnStartParams",
    "TurnStartResponse",
    "TurnSteerParams",
    "TurnSteerResponse",
    "TurnInterruptParams",
    "TurnInterruptResponse",
    "CommandExecutionRequestApprovalParams",
    "CommandExecutionRequestApprovalResponse",
    "FileChangeRequestApprovalParams",
    "FileChangeRequestApprovalResponse",
    "PermissionsRequestApprovalParams",
    "PermissionsRequestApprovalResponse",
    "McpServerElicitationRequestParams",
    "McpServerElicitationRequestResponse",
    "ToolRequestUserInputParams",
    "ToolRequestUserInputResponse",
    "DynamicToolCallResponse",
    "ErrorNotification",
    "ThreadStartedNotification",
    "ThreadTokenUsageUpdatedNotification",
    "TurnStartedNotification",
    "TurnCompletedNotification",
    "TurnPlanUpdatedNotification",
    "ItemStartedNotification",
    "ItemCompletedNotification",
    "AgentMessageDeltaNotification",
    "PlanDeltaNotification",
    "CommandExecutionOutputDeltaNotification",
    "FileChangeOutputDeltaNotification",
    "ServerRequestResolvedNotification",
    "AccountRateLimitsUpdatedNotification",
    "ReasoningSummaryTextDeltaNotification",
    "ReasoningTextDeltaNotification",
    "ContextCompactedNotification",
    "ModelReroutedNotification",
    "WarningNotification",
];

const KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "if", "impl", "in",
    "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

fn pascal(text: &str) -> String {
    let mut out = String::new();
    for chunk in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut chars = chunk.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() {
        return "Empty".into();
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'V');
    }
    out
}

fn snake(text: &str) -> String {
    let mut out = String::new();
    let mut previous: Option<char> = None;
    for c in text.chars() {
        if c.is_ascii_uppercase() {
            if previous.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit()) {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
        previous = Some(c);
    }
    let out = out.trim_end_matches('_').to_owned();
    let out = if out.is_empty() {
        "value".to_owned()
    } else {
        out
    };
    let out = if out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("v{out}")
    } else {
        out
    };
    if KEYWORDS.contains(&out.as_str()) {
        format!("r#{out}")
    } else {
        out
    }
}

fn screaming(method: &str) -> String {
    snake(&method.replace('/', "_"))
        .trim_start_matches("r#")
        .to_ascii_uppercase()
}

fn catch_all(used: &HashSet<String>) -> String {
    ["Unknown", "Unrecognized", "OtherKind"]
        .into_iter()
        .find(|name| !used.contains(*name))
        .unwrap_or("OtherKind")
        .to_owned()
}

fn defaultable(ty: &str) -> bool {
    ty.starts_with("Option<")
        || ty.starts_with("Vec<")
        || ty.starts_with("std::collections::BTreeMap<")
        || matches!(
            ty,
            "String" | "bool" | "i64" | "u64" | "f64" | "serde_json::Value" | "()"
        )
}

fn is_null(schema: &Value) -> bool {
    schema["type"].as_str() == Some("null")
}

fn ref_name(schema: &Value) -> Option<String> {
    schema["$ref"]
        .as_str()
        .and_then(|r| r.rsplit('/').next())
        .map(str::to_owned)
}

fn single_string(schema: &Value) -> Option<String> {
    let values = schema["enum"].as_array()?;
    (values.len() == 1)
        .then(|| values[0].as_str().map(str::to_owned))
        .flatten()
        .or_else(|| schema["const"].as_str().map(str::to_owned))
}

fn string_values(schema: &Value) -> Option<Vec<String>> {
    if let Some(value) = schema["const"].as_str() {
        return Some(vec![value.to_owned()]);
    }
    let values = schema["enum"].as_array()?;
    values
        .iter()
        .map(|value| value.as_str().map(str::to_owned))
        .collect()
}

fn alternatives(schema: &Value) -> Option<&Vec<Value>> {
    schema["oneOf"].as_array().or_else(|| {
        if schema.get("properties").is_some() {
            None
        } else {
            schema["anyOf"].as_array()
        }
    })
}

struct Gen {
    defs: Map<String, Value>,
    out: String,
    emitted: BTreeSet<String>,
    queue: VecDeque<(String, Value)>,
    taken: HashSet<String>,
    direct: HashMap<String, BTreeSet<String>>,
    no_default: bool,
}

impl Gen {
    fn new(defs: Map<String, Value>) -> Self {
        let taken = defs.keys().cloned().collect();
        Self {
            defs,
            out: String::new(),
            emitted: BTreeSet::new(),
            queue: VecDeque::new(),
            taken,
            direct: HashMap::new(),
            no_default: false,
        }
    }

    fn fresh(&mut self, wanted: &str) -> String {
        let mut name = wanted.to_owned();
        let mut n = 2;
        while self.taken.contains(&name) {
            name = format!("{wanted}{n}");
            n += 1;
        }
        self.taken.insert(name.clone());
        name
    }

    fn want(&mut self, name: &str) {
        if self.emitted.insert(name.to_owned()) {
            let schema = self
                .defs
                .get(name)
                .cloned()
                .unwrap_or_else(|| panic!("no definition {name}"));
            self.queue.push_back((name.to_owned(), schema));
        }
    }

    fn direct_refs(&self, schema: &Value, into: &mut BTreeSet<String>) {
        if let Some(name) = ref_name(schema) {
            into.insert(name);
            return;
        }
        match schema {
            Value::Object(map) => {
                for (key, value) in map {
                    if key == "items" || key == "additionalProperties" {
                        continue;
                    }
                    self.direct_refs(value, into);
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.direct_refs(item, into);
                }
            }
            _ => {}
        }
    }

    fn reaches(&mut self, from: &str, to: &str) -> bool {
        let mut seen = HashSet::new();
        let mut stack = vec![from.to_owned()];
        while let Some(name) = stack.pop() {
            if name == to {
                return true;
            }
            if !seen.insert(name.clone()) {
                continue;
            }
            let refs = match self.direct.get(&name) {
                Some(refs) => refs.clone(),
                None => {
                    let mut refs = BTreeSet::new();
                    if let Some(schema) = self.defs.get(&name) {
                        self.direct_refs(schema, &mut refs);
                    }
                    self.direct.insert(name.clone(), refs.clone());
                    refs
                }
            };
            stack.extend(refs);
        }
        false
    }

    fn ty(&mut self, schema: &Value, owner: &str, hint: &str, boxed: bool) -> String {
        if let Some(name) = ref_name(schema) {
            self.want(&name);
            return if boxed && self.reaches(&name, owner) {
                format!("Box<{name}>")
            } else {
                name
            };
        }
        if let Some(all) = schema["allOf"].as_array() {
            if all.len() == 1 {
                return self.ty(&all[0], owner, hint, boxed);
            }
        }
        for key in ["anyOf", "oneOf"] {
            if let Some(alts) = schema[key].as_array() {
                let real: Vec<&Value> = alts.iter().filter(|alt| !is_null(alt)).collect();
                if real.len() + 1 == alts.len() && real.len() == 1 {
                    let inner = self.ty(real[0], owner, hint, boxed);
                    return format!("Option<{inner}>");
                }
            }
        }
        if let Some(types) = schema["type"].as_array() {
            let real: Vec<&Value> = types
                .iter()
                .filter(|t| t.as_str() != Some("null"))
                .collect();
            if real.len() == 1 {
                let mut single = schema.clone();
                single["type"] = real[0].clone();
                let inner = self.ty(&single, owner, hint, boxed);
                return if types.len() > real.len() {
                    format!("Option<{inner}>")
                } else {
                    inner
                };
            }
            return "serde_json::Value".into();
        }
        if alternatives(schema).is_some() {
            let name = self.fresh(hint);
            self.emitted.insert(name.clone());
            self.queue.push_back((name.clone(), schema.clone()));
            return name;
        }
        match schema["type"].as_str() {
            Some("string") => match string_values(schema) {
                Some(values) if values.len() > 1 => {
                    let name = self.fresh(hint);
                    self.emitted.insert(name.clone());
                    self.queue.push_back((name.clone(), schema.clone()));
                    name
                }
                _ => "String".into(),
            },
            Some("integer") => {
                if schema["format"]
                    .as_str()
                    .is_some_and(|format| format.starts_with("uint"))
                {
                    "u64".into()
                } else {
                    "i64".into()
                }
            }
            Some("number") => "f64".into(),
            Some("boolean") => "bool".into(),
            Some("null") => "()".into(),
            Some("array") => {
                let inner = self.ty(&schema["items"], owner, &format!("{hint}Item"), false);
                format!("Vec<{inner}>")
            }
            Some("object") | None if schema.get("properties").is_some() => {
                let name = self.fresh(hint);
                self.emitted.insert(name.clone());
                self.queue.push_back((name.clone(), schema.clone()));
                name
            }
            Some("object") => match schema.get("additionalProperties") {
                Some(extra) if extra.is_object() && !extra.as_object().unwrap().is_empty() => {
                    let inner = self.ty(extra, owner, &format!("{hint}Value"), false);
                    format!("std::collections::BTreeMap<String, {inner}>")
                }
                _ => "serde_json::Value".into(),
            },
            _ => "serde_json::Value".into(),
        }
    }

    fn fields(
        &mut self,
        schema: &Value,
        owner: &str,
        hint: &str,
        skip: Option<&str>,
        optional_all: bool,
    ) -> Vec<String> {
        let mut properties: BTreeMap<String, Value> = schema["properties"]
            .as_object()
            .map(|map| map.clone().into_iter().collect())
            .unwrap_or_default();
        let mut required: BTreeSet<String> = schema["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        for key in ["anyOf", "oneOf"] {
            if schema.get("properties").is_some() {
                for alt in schema[key].as_array().into_iter().flatten() {
                    for (name, value) in alt["properties"].as_object().into_iter().flatten() {
                        properties
                            .entry(name.clone())
                            .or_insert_with(|| value.clone());
                    }
                }
            }
        }
        if optional_all {
            required.clear();
        }
        let mut used = HashSet::new();
        let mut lines = Vec::new();
        for (json, field) in properties {
            if Some(json.as_str()) == skip {
                continue;
            }
            let mut rust = snake(&json);
            while !used.insert(rust.clone()) {
                rust.push('_');
            }
            let named = pascal(&json);
            let field_hint = if hint.ends_with(&named) {
                hint.to_owned()
            } else {
                format!("{hint}{named}")
            };
            let ty = self.ty(&field, owner, &field_hint, true);
            let (ty, optional) = if required.contains(&json) {
                (ty.clone(), ty.starts_with("Option<"))
            } else if ty.starts_with("Option<") {
                (ty, true)
            } else {
                (format!("Option<{ty}>"), true)
            };
            let attrs = if optional {
                format!(
                    "#[serde(rename = {json:?}, default, skip_serializing_if = \"Option::is_none\")]"
                )
            } else if ty.starts_with("Vec<") && field.get("default").is_some() {
                format!("#[serde(rename = {json:?}, default)]")
            } else {
                format!("#[serde(rename = {json:?})]")
            };
            if !defaultable(&ty) {
                self.no_default = true;
            }
            lines.push(format!("    {attrs}\n    pub {rust}: {ty},"));
        }
        lines
    }

    fn emit(&mut self, name: &str, schema: &Value) {
        if let Some(values) = string_values(schema).filter(|_| schema.get("properties").is_none()) {
            self.string_enum(name, &values);
            return;
        }
        if let Some(alts) = alternatives(schema) {
            let alts = alts.clone();
            let real: Vec<Value> = alts.iter().filter(|alt| !is_null(alt)).cloned().collect();
            if real.len() < alts.len() {
                let inner = self.fresh(&format!("{name}Value"));
                self.emitted.insert(inner.clone());
                let mut rest = schema.clone();
                rest["oneOf"] = Value::Array(real);
                if let Some(map) = rest.as_object_mut() {
                    map.remove("anyOf");
                }
                writeln!(self.out, "pub type {name} = Option<{inner}>;\n").unwrap();
                self.emit(&inner, &rest);
                return;
            }
            if real.iter().all(|alt| string_values(alt).is_some()) {
                let values: Vec<String> = real
                    .iter()
                    .flat_map(|alt| string_values(alt).unwrap_or_default())
                    .collect();
                self.string_enum(name, &values);
                return;
            }
            if let Some(tag) = self.tag_of(&real) {
                self.tagged(name, &tag, &real);
                return;
            }
            self.untagged(name, &real);
            return;
        }
        if schema.get("properties").is_some() || schema["type"].as_str() == Some("object") {
            if schema.get("properties").is_none() {
                let ty = self.ty(schema, name, &format!("{name}Map"), false);
                writeln!(self.out, "pub type {name} = {ty};\n").unwrap();
                return;
            }
            self.no_default = false;
            let fields = self.fields(schema, name, name, None, false);
            let default = if self.no_default { "" } else { "Default, " };
            writeln!(
                self.out,
                "#[derive(Clone, Debug, {default}PartialEq, Serialize, Deserialize)]\npub struct {name} {{\n{}\n}}\n",
                fields.join("\n")
            )
            .unwrap();
            return;
        }
        let ty = self.ty(schema, name, &format!("{name}Inner"), false);
        writeln!(self.out, "pub type {name} = {ty};\n").unwrap();
    }

    fn string_enum(&mut self, name: &str, values: &[String]) {
        let mut used = HashSet::new();
        let mut variants = Vec::new();
        for value in values {
            let mut variant = pascal(value);
            while !used.insert(variant.clone()) {
                variant.push('_');
            }
            variants.push(format!("    #[serde(rename = {value:?})]\n    {variant},"));
        }
        let other = catch_all(&used);
        variants.push(format!("    #[serde(other)]\n    {other},"));
        writeln!(
            self.out,
            "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]\npub enum {name} {{\n{}\n}}\n",
            variants.join("\n")
        )
        .unwrap();
    }

    fn tag_of(&self, alts: &[Value]) -> Option<String> {
        let first = alts.first()?["properties"].as_object()?;
        first
            .keys()
            .find(|key| {
                alts.iter().all(|alt| {
                    single_string(&alt["properties"][key.as_str()]).is_some()
                        && alt["required"]
                            .as_array()
                            .is_some_and(|required| required.iter().any(|r| r == key.as_str()))
                })
            })
            .cloned()
    }

    fn tagged(&mut self, name: &str, tag: &str, alts: &[Value]) {
        let mut used = HashSet::new();
        let mut variants = Vec::new();
        for alt in alts {
            let value = single_string(&alt["properties"][tag]).unwrap_or_default();
            let mut variant = pascal(&value);
            while !used.insert(variant.clone()) {
                variant.push('_');
            }
            let fields = self.fields(alt, name, &format!("{name}{variant}"), Some(tag), false);
            if fields.is_empty() {
                variants.push(format!("    #[serde(rename = {value:?})]\n    {variant},"));
            } else {
                let fields: Vec<String> = fields
                    .iter()
                    .map(|field| {
                        field
                            .replace("\n    pub ", "\n        ")
                            .replace("    #[", "        #[")
                    })
                    .collect();
                variants.push(format!(
                    "    #[serde(rename = {value:?})]\n    {variant} {{\n{}\n    }},",
                    fields.join("\n")
                ));
            }
        }
        let other = catch_all(&used);
        variants.push(format!("    #[serde(other)]\n    {other},"));
        writeln!(
            self.out,
            "#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]\n#[serde(tag = {tag:?})]\npub enum {name} {{\n{}\n}}\n",
            variants.join("\n")
        )
        .unwrap();
    }

    fn untagged(&mut self, name: &str, alts: &[Value]) {
        let mut used = HashSet::new();
        let mut variants = Vec::new();
        let names: Vec<String> = alts.iter().filter_map(string_values).flatten().collect();
        let mut alts: Vec<&Value> = alts
            .iter()
            .filter(|alt| string_values(alt).is_none())
            .collect();
        if !names.is_empty() {
            let named = self.fresh(&format!("{name}Name"));
            self.emitted.insert(named.clone());
            self.string_enum_later(&named, names);
            used.insert("Named".to_owned());
            variants.push(format!("    Named({named}),"));
        }
        alts.sort_by_key(|alt| std::cmp::Reverse(alt["required"].as_array().map_or(0, Vec::len)));
        for (index, alt) in alts.into_iter().enumerate() {
            let title = alt["title"]
                .as_str()
                .map(|title| title.strip_suffix(name).unwrap_or(title).to_owned())
                .or_else(|| {
                    alt["required"]
                        .as_array()
                        .filter(|required| required.len() == 1)
                        .and_then(|required| required[0].as_str())
                        .map(pascal)
                })
                .unwrap_or_else(|| format!("V{index}"));
            let mut variant = pascal(&title);
            while !used.insert(variant.clone()) {
                variant.push('_');
            }
            if alt.get("properties").is_some() {
                let fields = self.fields(alt, name, &format!("{name}{variant}"), None, false);
                let fields: Vec<String> = fields
                    .iter()
                    .map(|field| {
                        field
                            .replace("\n    pub ", "\n        ")
                            .replace("    #[", "        #[")
                    })
                    .collect();
                variants.push(format!("    {variant} {{\n{}\n    }},", fields.join("\n")));
            } else {
                let ty = self.ty(alt, name, &format!("{name}{variant}"), true);
                variants.push(format!("    {variant}({ty}),"));
            }
        }
        writeln!(
            self.out,
            "#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]\n#[serde(untagged)]\npub enum {name} {{\n{}\n}}\n",
            variants.join("\n")
        )
        .unwrap();
    }

    fn string_enum_later(&mut self, name: &str, values: Vec<String>) {
        let schema = serde_json::json!({ "type": "string", "enum": values });
        self.queue.push_back((name.to_owned(), schema));
    }

    fn run(&mut self) {
        for root in ROOTS {
            self.want(root);
        }
        while let Some((name, schema)) = self.queue.pop_front() {
            self.emit(&name, &schema);
        }
    }
}

fn method_lists(dir: &Path) -> Vec<(&'static str, Vec<String>)> {
    [
        ("client_request", "ClientRequest.json"),
        ("server_request", "ServerRequest.json"),
        ("notification", "ServerNotification.json"),
    ]
    .into_iter()
    .map(|(module, file)| {
        let root: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(file)).unwrap()).unwrap();
        let mut methods: Vec<String> = root["oneOf"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|alt| alt["properties"]["method"]["enum"][0].as_str())
            .map(str::to_owned)
            .collect();
        methods.dedup();
        (module, methods)
    })
    .collect()
}

#[test]
#[ignore = "regenerates src/codex/protocol.rs from the installed Codex's schema"]
fn generate_codex_protocol() {
    let dir = PathBuf::from(std::env::var("MISTY_CODEX_SCHEMA").expect("MISTY_CODEX_SCHEMA"));
    let version = std::env::var("MISTY_CODEX_VERSION").expect("MISTY_CODEX_VERSION");
    let mut defs = Map::new();
    for file in [
        "codex_app_server_protocol.schemas.json",
        "codex_app_server_protocol.v2.schemas.json",
    ] {
        let root: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(file)).unwrap()).unwrap();
        for (name, schema) in root["definitions"].as_object().unwrap() {
            defs.insert(name.clone(), schema.clone());
        }
    }
    let mut generator = Gen::new(defs);
    generator.run();
    let mut text = String::new();
    writeln!(
        text,
        "// @generated by engine's codex_bindings test from {version} (`codex app-server generate-json-schema`). Do not edit."
    )
    .unwrap();
    text.push_str("#![allow(clippy::large_enum_variant, clippy::enum_variant_names)]\nuse serde::{Deserialize, Serialize};\n\n");
    writeln!(text, "pub const SCHEMA_VERSION: &str = {version:?};\n").unwrap();
    for (module, methods) in method_lists(&dir) {
        writeln!(text, "pub mod {module} {{").unwrap();
        let mut used = HashSet::new();
        for method in methods {
            let mut name = screaming(&method);
            while !used.insert(name.clone()) {
                name.push('_');
            }
            writeln!(text, "    pub const {name}: &str = {method:?};").unwrap();
        }
        writeln!(text, "}}\n").unwrap();
    }
    text.push_str(&generator.out);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/codex/protocol.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text.trim_end().to_owned() + "\n").unwrap();
    let formatted = std::process::Command::new("rustfmt")
        .args(["--edition", "2021"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(formatted.success());
}

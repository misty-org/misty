use super::{run_probe_for, EffortLevel, EngineModel, ModelDetails};
use std::collections::HashMap;

/// The levels `agy` puts at the end of a model's id, weakest first.
const EFFORTS: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];

pub const MANIFEST_AGY_MODELS: &[(&str, &str)] = &[
    ("gemini-4-carbon", "Gemini 4 Carbon"),
    ("gemini-4-argon", "Gemini 4 Argon"),
    ("gemini-3.8-flash", "Gemini 3.8 Flash"),
    ("gemini-3.8-flash-high", "Gemini 3.8 Flash (High)"),
    ("gemini-3.8-flash-medium", "Gemini 3.8 Flash (Medium)"),
    ("gemini-3.8-flash-low", "Gemini 3.8 Flash (Low)"),
];

pub async fn agy_catalog(bin: &str) -> super::EngineCatalog {
    if let Ok(stdout) = run_probe_for("agy", bin, &["models"], "models").await {
        let models = parse_agy_models_tsv(&stdout);
        if !models.is_empty() {
            return catalog_of(models);
        }
    }
    let fallback = MANIFEST_AGY_MODELS
        .iter()
        .map(|(id, name)| EngineModel {
            id: (*id).to_string(),
            name: Some((*name).to_string()),
            description: Some((*id).to_string()),
            provider: provider_of(id).to_string(),
            context_window: None,
        })
        .collect();
    catalog_of(fallback)
}

fn catalog_of(listed: Vec<EngineModel>) -> super::EngineCatalog {
    let (models, details) = grouped(listed);
    super::EngineCatalog::authoritative(models).with_details(details)
}

/// `agy` lists each effort as a model of its own. Here each model is listed once, with its levels
/// beside it; a turn puts the chosen level back on the id.
pub fn grouped(listed: Vec<EngineModel>) -> (Vec<EngineModel>, HashMap<String, ModelDetails>) {
    let mut models: Vec<EngineModel> = Vec::new();
    let mut levels: HashMap<String, Vec<&'static str>> = HashMap::new();
    for mut model in listed {
        let found = model.id.rsplit_once('-').and_then(|(base, tail)| {
            let level = EFFORTS.iter().find(|level| **level == tail)?;
            Some((base.to_string(), *level))
        });
        if let Some((base, level)) = found {
            levels.entry(base.clone()).or_default().push(level);
            model.id = base;
            model.description = None;
        }
        model.name = model.name.map(|name| without_effort(&name));
        if !models.iter().any(|known| known.id == model.id) {
            models.push(model);
        }
    }
    let details = levels
        .into_iter()
        .map(|(id, mut found)| {
            found.sort_by_key(|level| EFFORTS.iter().position(|known| known == level));
            let default = if found.contains(&"medium") {
                "medium"
            } else {
                found[0]
            };
            let facts = ModelDetails {
                efforts: Some(found.iter().map(|level| EffortLevel::bare(level)).collect()),
                default_effort: Some(default.to_string()),
                ..ModelDetails::default()
            };
            (id, facts)
        })
        .collect();
    (models, details)
}

/// "Gemini Neon (High)" is "Gemini Neon". Other brackets are part of the name.
fn without_effort(name: &str) -> String {
    name.strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" ("))
        .filter(|(_, tail)| {
            tail.eq_ignore_ascii_case("thinking")
                || EFFORTS.iter().any(|level| tail.eq_ignore_ascii_case(level))
        })
        .map_or_else(|| name.to_string(), |(base, _)| base.to_string())
}

pub fn parse_agy_models_tsv(stdout: &str) -> Vec<EngineModel> {
    let mut models = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() || !line.contains('\t') {
            continue;
        }
        let mut parts = line.splitn(2, '\t');
        let Some(id) = parts.next().map(str::trim).filter(|id| !id.is_empty()) else {
            continue;
        };
        if id.contains(' ') || !seen.insert(id.to_string()) {
            continue;
        }
        let name = parts
            .next()
            .map(str::trim)
            .filter(|name| !name.is_empty() && *name != id)
            .map(str::to_string);
        models.push(EngineModel {
            id: id.to_string(),
            name,
            description: None,
            provider: provider_of(id).to_string(),
            context_window: None,
        });
    }
    models
}

pub fn provider_of(id: &str) -> &'static str {
    let lower = id.to_ascii_lowercase();
    if lower.starts_with("claude") {
        "anthropic"
    } else if lower.starts_with("gpt") || lower.starts_with("o1") || lower.starts_with("o3") {
        "openai"
    } else {
        "google"
    }
}

#[cfg(test)]
#[path = "agy_tests.rs"]
mod tests;

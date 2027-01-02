//! What the agents on this computer can be asked for: their models and how much they may do alone.

use crate::engine::modes::{support, MistyMode};
use crate::engine::EngineKind;
use misty_core::protocol::HostProviderStatus;
use serde_json::{json, Value};

use crate::host::environment::approval_policy_rank;
use crate::host::runs::provider_probe::{ask_cli, find_in_path};
use crate::starts::models::agy;

const LEVELS: [&str; 3] = ["low", "medium", "high"];

/// Each agent another device can start here, with what it can choose.
pub(crate) fn described(agents: Vec<HostProviderStatus>, most: &str) -> Value {
    let most = approval_policy_rank(most).unwrap_or(1);
    agents
        .into_iter()
        .map(|agent| {
            let kind = EngineKind::from_id(&agent.id).filter(|_| agent.installed);
            let modes = kind.map(|kind| modes(kind, most)).unwrap_or_default();
            let mut shown = json!(agent);
            if let Some(kind) = kind.filter(|_| !modes.is_empty()) {
                shown["runs"] = json!(true);
                shown["name"] = json!(kind.display_name());
                shown["modes"] = json!(modes);
                shown["models"] = models(&agent.id);
            }
            shown
        })
        .collect()
}

fn modes(kind: EngineKind, most: u8) -> Vec<&'static str> {
    let support = support(kind, true, &[]);
    [
        MistyMode::Supervised,
        MistyMode::AcceptEdits,
        MistyMode::Plan,
        MistyMode::FullAccess,
    ]
    .into_iter()
    .filter(|mode| support.offers(*mode))
    // Nobody is at this computer to notice a command that ran without asking.
    .filter(|mode| kind.asks_first() || *mode == MistyMode::FullAccess)
    .map(MistyMode::id)
    .filter(|id| approval_policy_rank(&id.replace('-', "_")).is_some_and(|rank| rank <= most))
    .collect()
}

fn models(agent: &str) -> Value {
    match agent {
        "claude" => json!([
            { "id": "opus", "label": "Opus", "efforts": levels(&LEVELS), "default": false },
            { "id": "sonnet", "label": "Sonnet", "efforts": levels(&LEVELS), "default": false },
            { "id": "haiku", "label": "Haiku", "default": false },
        ]),
        "codex" => said("codex", &["debug", "models"])
            .map(|text| codex_models(&text))
            .unwrap_or_else(|| json!([])),
        "agy" => said("agy", &["models"])
            .map(|text| listed_models(&text))
            .unwrap_or_else(|| json!([])),
        _ => json!([]),
    }
}

fn said(binary: &str, args: &[&str]) -> Option<String> {
    ask_cli(&find_in_path(binary)?, args)
}

fn levels(ids: &[&str]) -> Value {
    ids.iter().map(|id| json!({ "id": id })).collect()
}

fn codex_models(text: &str) -> Value {
    let told: Value = serde_json::from_str(text).unwrap_or_default();
    told["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|model| model["visibility"] == "list")
        .filter_map(|model| {
            let id = model["slug"].as_str().filter(|id| !id.is_empty())?;
            let efforts: Vec<&str> = model["supported_reasoning_levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|level| level["effort"].as_str())
                .collect();
            Some(json!({
                "id": id,
                "label": model["display_name"].as_str().unwrap_or(id),
                "efforts": levels(&efforts),
                "defaultEffort": model["default_reasoning_level"],
                "default": false,
            }))
        })
        .collect()
}

fn listed_models(text: &str) -> Value {
    let (models, details) = agy::grouped(agy::parse_agy_models_tsv(text));
    models
        .into_iter()
        .map(|model| {
            let facts = details.get(&model.id);
            let mut shown = json!({
                "id": model.id,
                "label": model.name.as_deref().unwrap_or(&model.id),
                "default": false,
            });
            if let Some(facts) = facts {
                shown["efforts"] = json!(facts.efforts);
                shown["defaultEffort"] = json!(facts.default_effort);
            }
            shown
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_offers_only_what_this_computer_allows() {
        let most = approval_policy_rank("accept_edits").unwrap();
        assert_eq!(
            modes(EngineKind::Claude, most),
            ["supervised", "accept-edits", "plan"]
        );
        assert!(!modes(EngineKind::GEMINI, most).contains(&"accept-edits"));
        assert!(modes(EngineKind::HERMES, most).is_empty());
        let all = approval_policy_rank("full_access").unwrap();
        assert_eq!(modes(EngineKind::HERMES, all), ["full-access"]);
    }

    #[test]
    fn hidden_models_are_left_out() {
        let text = r#"{"models":[
            {"slug":"one","display_name":"One","visibility":"list","default_reasoning_level":"medium",
             "supported_reasoning_levels":[{"effort":"low"},{"effort":"medium"}]},
            {"slug":"two","visibility":"hide"}]}"#;
        let models = codex_models(text);
        assert_eq!(models.as_array().unwrap().len(), 1);
        assert_eq!(
            models[0]["efforts"],
            json!([{ "id": "low" }, { "id": "medium" }])
        );
        assert_eq!(models[0]["defaultEffort"], "medium");
        assert_eq!(codex_models("no")[0], Value::Null);
    }

    #[test]
    fn a_plain_list_of_models_is_read() {
        let models = listed_models("Models\ngemini-x\tGemini X\n");
        assert_eq!(
            models,
            json!([{ "id": "gemini-x", "label": "Gemini X", "default": false }])
        );
    }
}

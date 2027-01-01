#[cfg(test)]
pub(crate) use misty_agents::starts::models::codex::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_explicit_one_million_context_from_native_config() {
        let model =
            parse_codex_config_model("model = 'large'\nmodel_context_window = 1000000").unwrap();
        assert_eq!(model.context_window, Some(1_000_000));
        assert_eq!(
            parse_codex_config_model("model = 'default'")
                .unwrap()
                .context_window,
            None
        );
    }

    #[test]
    fn codex_catalog_keeps_only_picker_visible_entries() {
        let stdout = r#"{"models":[
          {"slug":"gpt-5.6-sol","display_name":"GPT-5.6-Sol","visibility":"list","context_window":272000},
          {"slug":"gpt-daybreak-blue-latest","display_name":"Daybreak Blue","visibility":"hide","context_window":272000},
          {"slug":"gpt-5.5","display_name":"GPT-5.5","visibility":"list","context_window":272000},
          {"slug":"gpt-5.5","display_name":"GPT-5.5","visibility":"list","context_window":272000}
        ]}"#;
        let models = parse_codex_models_json(stdout).unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gpt-5.6-sol");
        assert_eq!(models[0].name.as_deref(), Some("GPT-5.6-Sol"));
        assert_eq!(models[0].context_window, Some(272_000));
        assert_eq!(models[1].id, "gpt-5.5");
    }

    #[test]
    fn codex_details_carry_its_own_levels_and_default() {
        let stdout = r#"{"models":[
          {"slug":"gpt-5.6-luna","display_name":"GPT-5.6-Luna","description":"Older fast model.","visibility":"list",
           "default_reasoning_level":"medium","context_window":272000,
           "supported_reasoning_levels":[{"effort":"low","description":"Fast"},{"effort":"max","description":"Deepest"}]},
          {"slug":"hidden","visibility":"hide","supported_reasoning_levels":[]}
        ]}"#;
        let details = parse_codex_model_details(stdout);
        assert!(!details.contains_key("hidden"));
        let luna = &details["gpt-5.6-luna"];
        assert_eq!(luna.detail.as_deref(), Some("Older fast model."));
        assert_eq!(luna.default_effort.as_deref(), Some("medium"));
        let levels = luna.efforts.as_ref().unwrap();
        assert_eq!(
            levels
                .iter()
                .map(|level| level.id.as_str())
                .collect::<Vec<_>>(),
            ["low", "max"]
        );
        assert_eq!(levels[1].description.as_deref(), Some("Deepest"));
        assert!(luna.fast.is_none());
        let tiered = parse_codex_model_details(
            r#"{"models":[{"slug":"m","visibility":"list","service_tiers":[{"id":"priority","name":"Priority"}]}]}"#,
        );
        let fast = tiered["m"].fast.as_ref().unwrap();
        assert_eq!(
            (fast.label.as_str(), fast.tier.as_str()),
            ("Priority", "priority")
        );
    }
}

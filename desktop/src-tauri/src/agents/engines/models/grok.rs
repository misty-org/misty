#[cfg(test)]
pub(crate) use misty_agents::starts::models::grok::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grok_config_models_default_first_then_sorted() {
        let toml = "\
[models]
default = \"grok-4.6\"

[model.\"grok-4.5\"]
name = \"Grok 4.5\"
context_window = 131072

[model.\"grok-4.6\"]
name = \"Grok 4.6\"
api_backend = \"responses\"
context_window = 200000
";
        let models = parse_grok_config_models(toml);
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["grok-4.6", "grok-4.5"]);
        assert_eq!(models[0].name.as_deref(), Some("Grok 4.6"));
        assert_eq!(models[0].context_window, Some(200_000));
        assert_eq!(models[1].context_window, Some(131_072));
    }

    #[test]
    fn grok_config_models_scalar_model_is_single_entry() {
        let models = parse_grok_config_models("model = \"grok-4.6\"\n");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "grok-4.6");
        assert!(parse_grok_config_models("not [valid").is_empty());
        assert!(parse_grok_config_models("[session]\n").is_empty());
    }

    #[test]
    fn grok_config_models_name_matching_alias_is_dropped() {
        let toml = "\
[model.\"grok-4.6\"]
name = \"grok-4.6\"
";
        let models = parse_grok_config_models(toml);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].name, None);
    }
}

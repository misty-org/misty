use super::*;

fn recipe(voices: &str) -> SpeechRecipe {
    let recipe: models_runtime::Recipe =
        serde_json::from_str(&format!(r#"{{"speech": {{"voices": {voices}}}}}"#)).unwrap();
    recipe.speech.unwrap()
}

#[test]
fn a_voice_is_spoken_by_its_key_else_by_the_models_first() {
    let two = recipe(
        r#"[{"key": "qwen-ryan", "speaker": "ryan", "name": "Ryan", "gender": "male"},
            {"key": "qwen-serena", "speaker": "serena", "name": "Serena", "gender": "female"}]"#,
    );
    assert_eq!(key_in(&two, Some("qwen-serena")).unwrap(), "qwen-serena");
    assert_eq!(key_in(&two, Some("kokoro-heart")).unwrap(), "qwen-ryan");
    assert_eq!(key_in(&two, None).unwrap(), "qwen-ryan");
    assert_eq!(
        key_in(&recipe("[]"), Some("qwen-ryan")).unwrap_err(),
        missing()
    );
}

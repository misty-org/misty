use super::pad_token;

#[test]
fn a_padding_token_comes_from_the_configs_before_the_vocabulary() {
    let tokenizer: tokenizers::Tokenizer = crate::tests::onnx::word_tokenizer(&crate::tests::WORDS)
        .parse()
        .unwrap();
    let config = serde_json::json!({"text_config": {"pad_token_id": 4}});
    assert_eq!(
        pad_token(&tokenizer, &[None, Some(&config)]),
        (4, "</s>".to_string())
    );
    let named = serde_json::json!({"pad_token": {"content": "dog"}});
    assert_eq!(
        pad_token(&tokenizer, &[Some(&named)]),
        (6, "dog".to_string())
    );
    assert_eq!(pad_token(&tokenizer, &[]), (4, "</s>".to_string()));
}

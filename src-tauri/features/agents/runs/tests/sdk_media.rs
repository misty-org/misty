mod support;

use agent_runs::model_calls::{
    embed_many, resolve_embedding_model, Credential, ModelError, ModelRoute, ProviderId,
};
use support::{serve_replies, MockServer, Reply};

fn route_at(provider: ProviderId, server: &MockServer) -> ModelRoute {
    ModelRoute {
        reasoning: None,
        credential: Credential {
            provider,
            api_key: "secret-key-value".into(),
            base_url: Some(server.base_url.clone()),
        },
    }
}

#[tokio::test]
async fn a_key_echoed_in_a_failure_never_comes_out() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::new();
    let echo =
        r#"{"error":{"message":"Bad key secret-key-value.","type":"x","code":1,"status":"BAD"}}"#;
    for (provider, model_id) in [
        (ProviderId::Openai, "openai/m"),
        (ProviderId::Nvidia, "nvidia/m"),
        (ProviderId::Google, "google/m"),
        (ProviderId::Gateway, "gateway/m"),
    ] {
        let server = serve_replies(vec![Reply::new(400, "application/json", echo)]).await;
        let model =
            resolve_embedding_model(model_id, &route_at(provider, &server), &client).unwrap();
        let error = embed_many(model.as_ref(), &["a".to_owned()], None, Some(0))
            .await
            .unwrap_err();
        assert!(
            !error.to_string().contains("secret-key-value"),
            "{model_id}: {error}"
        );
    }
}

#[tokio::test]
async fn a_provider_without_embedding_models_says_so() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::new();
    let route = |provider| ModelRoute {
        reasoning: None,
        credential: Credential {
            provider,
            api_key: "secret-key-value".into(),
            base_url: None,
        },
    };
    let code = |error: ModelError| match error {
        ModelError::Setup { code, .. } => code,
        other => panic!("expected a setup error, got {other}"),
    };
    assert_eq!(
        code(
            resolve_embedding_model("anthropic/x", &route(ProviderId::Anthropic), &client)
                .err()
                .unwrap()
        ),
        "model_unsupported"
    );
}

#[tokio::test]
async fn embed_retries_each_call_alone() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::new();
    let replies = vec![
        Reply::new(429, "application/json", r#"{"error":{"message":"Slow."}}"#)
            .with_header("retry-after-ms", "1"),
        Reply::new(
            200,
            "application/json",
            r#"{"data":[{"embedding":[1,2]}],"usage":{"prompt_tokens":3}}"#,
        ),
    ];
    let server = serve_replies(replies).await;
    let model =
        resolve_embedding_model("openai/m", &route_at(ProviderId::Openai, &server), &client)
            .unwrap();
    let result = embed_many(model.as_ref(), &["a".to_owned()], None, Some(1))
        .await
        .unwrap();
    assert_eq!(result.embeddings, vec![vec![1.0, 2.0]]);
    assert_eq!(result.tokens, Some(3));
    assert_eq!(server.captured.lock().unwrap().len(), 2);
}

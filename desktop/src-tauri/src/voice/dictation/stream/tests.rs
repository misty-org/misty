use super::*;

#[tokio::test]
async fn a_cancelled_permission_request_cannot_later_claim_the_microphone() {
    let id = uuid::Uuid::new_v4().to_string();
    let token = reserve("test-owner", Some(&id)).unwrap();
    assert!(!revoke_pending("wrong-window", Some(&id)));
    assert!(!revoke_pending("test-owner", Some("wrong-session")));
    assert!(revoke_pending("test-owner", Some(&id)));
    timeout(Duration::from_secs(1), token.0.cancelled.notified())
        .await
        .expect("cancellation must also interrupt in-flight model verification");
    let next = reserve("test-owner", Some(&id)).unwrap();
    assert!(has_pending());
    assert!(reserve("another", Some(&id)).is_err());
    assert!(token.claim().is_err());
    assert!(next.claim().is_ok());
    let closing = reserve("test-owner", Some(&id)).unwrap();
    revoke_pending("test-owner", None);
    assert!(closing.claim().is_err());
    assert!(!has_pending());
}

#[test]
fn streaming_requires_the_same_enabled_local_selection_and_a_private_output() {
    let mut config = WhisperServerConfig {
        mode: "cli".into(),
        model: "ggml-base".into(),
        ..Default::default()
    };
    let mut opts = DictationStopOptions {
        mode: Some("local".into()),
        model_id: Some("ggml-base".into()),
        preview_id: Some(uuid::Uuid::new_v4().to_string()),
        ..Default::default()
    };
    assert!(!matches(&config, &opts));
    config.preview_drafts = true;
    assert!(matches(&config, &opts));
    config.mode = "external".into();
    assert!(!matches(&config, &opts));
    config.mode = "cli".into();
    opts.include_audio = Some(true);
    assert!(!matches(&config, &opts));
    opts.include_audio = Some(false);
    opts.model_id = Some("ggml-base.en".into());
    assert!(!matches(&config, &opts));
    opts.model_id = Some("ggml-base".into());
    opts.translate_to_english = Some(true);
    assert!(!matches(&config, &opts));
    config.translate_drafts = true;
    assert!(matches(&config, &opts));
    opts.openai_base_url = Some("https://example.invalid".into());
    assert!(!matches(&config, &opts));
    opts.openai_base_url = None;
    opts.preview_id = None;
    assert!(!matches(&config, &opts));
}

#[test]
fn lagging_preview_reader_skips_backlog_and_ignores_silence() {
    let mut cursor = 0;
    let mut data = vec![0; STEP];
    assert!(next(&data, &mut cursor).is_none());
    assert_eq!(cursor, STEP);
    data.extend(vec![500; STEP - 1]);
    assert!(next(&data, &mut cursor).is_none());
    data.push(700);
    assert_eq!(next(&data, &mut cursor).unwrap(), data);
    data.extend(vec![501; WINDOW * 3]);
    let window = next(&data, &mut cursor).unwrap();
    assert_eq!(window, vec![501; WINDOW]);
    assert_eq!(cursor, data.len());
    assert!(next(&data, &mut cursor).is_none());
    assert_eq!(data[STEP * 2 - 1], 700);
}
#[tokio::test]
async fn draft_model_must_match_the_catalog_pin_before_capture() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.bin");
    let model = catalog::ModelCatalogEntry {
        id: "test",
        filename: "local.bin",
        name: "Test",
        size_mb: 1,
        url: "",
        bytes: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        multilingual: true,
    };
    std::fs::write(&path, b"abc").unwrap();
    verify(&path, &model).await.unwrap();
    std::fs::write(&path, b"abd").unwrap();
    assert!(verify(&path, &model).await.is_err());
    std::fs::write(&path, b"ab").unwrap();
    assert!(verify(&path, &model).await.is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn local_draft_worker_reads_wav_stdin_and_uses_only_the_selected_options() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("synthetic-reader");
    let model = dir.path().join("ggml-base.bin");
    let script = r#"#!/bin/sh
test "$1" = "-m" && test "$3" = "-f" && test "$4" = "-" && test "$5" = "--no-prints" || exit 7
test "$6" = "-l" && test "$7" = "fr" && test "$8" = "--no-timestamps" && test "$9" = "--translate" || exit 8
test "$(head -c4)" = "RIFF" || exit 9
cat >/dev/null
printf '[diagnostic]\n  local text  \n'
"#;
    std::fs::write(&binary, script).unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let engine = Engine {
        binary,
        model,
        language: "fr-FR".into(),
        translate: true,
    };
    assert_eq!(
        infer(&engine, &vec![800; RATE], Duration::from_secs(5))
            .await
            .unwrap(),
        "local text"
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

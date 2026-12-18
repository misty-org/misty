use super::*;
use serde_json::json;

#[test]
fn only_dedicated_usage_commands_qualify() {
    assert!(grok_supports_usage(
        "Grok\nCommands:\n  usage   Display quota\nOptions:\n"
    ));
    assert!(!grok_supports_usage(
        "Commands:\n  ask\nOptions:\n  usage summary"
    ));
    assert!(!grok_supports_usage("Usage: grok [prompt]"));
    assert!(!agy_supports_usage("1.5.21"));
    assert!(!agy_supports_usage("1.5.22-rc"));
    assert!(agy_supports_usage("1.5.22\n"));
    assert!(agy_supports_usage("v1.6.0"));
    assert!(Provider::parse("agy -p").is_err());
    assert!(Provider::parse("grok --help").is_err());
}

#[test]
fn grok_keeps_only_the_meter_and_plan_without_cli_identity_fields() {
    let raw = json!({"status":"ok","plan":"Pro","period":"monthly","usedPercent":87.5,"resetsAt":"2030-01-01T00:00:00Z","email":"person@example.org","auth":"secret"});
    let row = parse_grok(&format!("log line\n{raw}\n")).unwrap();
    assert_eq!(row.id, "grok");
    assert_eq!(row.plan.as_deref(), Some("Pro"));
    assert_eq!(row.windows[0].id, "monthly");
    assert_eq!(row.windows[0].used_percent, 87.5);
    assert_eq!(row.windows[0].resets_at, Some(1893456000000));
    let text = serde_json::to_string(&row).unwrap();
    assert!(!text.contains("example.org"));
    assert!(!text.contains("secret"));
    assert!(parse_grok(r#"{"status":"ok","usedPercent":"oops"}"#).is_none());
    let row = parse_grok(r#"{"status":"ok","usedPercent":105}"#).unwrap();
    assert_eq!(row.windows[0].used_percent, 100.0);
    assert_eq!(row.windows[0].id, "weekly");
}

#[test]
fn antigravity_preserves_groups_unknown_windows_and_drops_unmetered_or_unverified_entries() {
    let reading = json!({"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
      {"name":"Gemini","buckets":[
        {"id":"gemini-5h","name":"5h","window":"5h","remaining_fraction":0.7},
        {"id":"gemini-weekly","name":"weekly","window":"weekly","remaining_fraction":0.25,"reset_time":"1970-01-01T00:00:00Z"},
        {"id":"ignored","remaining_fraction":1,"disabled":true}
      ]},
      {"name":"Third party","buckets":[{"id":"3p","window":"special","remaining_fraction":0}]}
    ]}}});
    let row = parse_agy(&format!("log line\n{reading}")).unwrap();
    assert_eq!(row.id, "agy");
    assert_eq!(row.windows.len(), 3);
    assert_eq!(row.windows[0].used_percent, 30.0);
    assert_eq!(row.windows[0].kind, KIND_SESSION);
    assert_eq!(row.windows[0].label.as_deref(), Some("Gemini 5h"));
    assert_eq!(row.windows[1].kind, KIND_WEEKLY);
    assert_eq!(row.windows[1].resets_at, None);
    assert_eq!(row.windows[2].window_seconds, None);
    assert_eq!(row.windows[2].used_percent, 100.0);
    assert!(parse_agy(&format!("{reading}\n{}", json!({"num_turns":1}))).is_none());
    assert!(parse_agy(&format!("{reading}\n{}", json!({"conversation_id":"id"}))).is_none());
    assert!(
        parse_agy(r#"{"status":"SUCCESS","command":{"name":"ask","data":{"groups":[]}}}"#)
            .is_none()
    );
    let empty =
        parse_agy(r#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[]}}}"#)
            .unwrap();
    assert_eq!(empty.status, "noQuota");
    assert!(empty.windows.is_empty());
}

#[test]
fn classifies_proxy_unsupported_and_signed_out_cli_failures() {
    assert_eq!(
        classify_failure(
            Provider::Antigravity,
            "",
            "proxyconnect tcp: dial tcp 127.0.0.1:7890: connect: connection refused"
        ),
        "offline"
    );
    assert_eq!(
        classify_failure(
            Provider::Grok,
            "",
            "Error: `grok usage` can't show your plan's usage here yet. Run /usage inside grok instead."
        ),
        "unsupported"
    );
    assert_eq!(
        classify_failure(
            Provider::Grok,
            "",
            "error: unrecognized subcommand 'usage'"
        ),
        "unsupported"
    );
    assert_eq!(
        classify_failure(Provider::Antigravity, "", "Please sign in first"),
        "signedOut"
    );
    assert_eq!(
        classify_failure(Provider::Antigravity, "", "something unexpected"),
        "error"
    );
}

use std::path::PathBuf;

use super::*;

#[test]
fn only_what_the_log_says_after_the_prompt_counts() {
    let home = std::env::temp_dir().join(format!("misty-kimi-{}", std::process::id()));
    let folder: PathBuf = home.join("sessions/w/s-1/agents/main");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("wire.jsonl");
    let old = "{\"type\":\"turn.ended\",\"agentId\":\"main\",\"reason\":\"failed\"}\n";
    std::fs::write(&file, old).unwrap();
    let env = [(
        OsString::from("KIMI_CODE_HOME"),
        home.clone().into_os_string(),
    )];
    let log = Log::mark(&env, "s-1").unwrap();
    assert!(ended(&file, log.from).is_none());
    let new = "{\"type\":\"turn.ended\",\"agentId\":\"main\",\"reason\":\"failed\",\"error\":{\"code\":\"provider.rate_limit\",\"message\":\"Slow down\"}}\n";
    std::fs::write(&file, format!("{old}{new}")).unwrap();
    let failure = failure(&ended(&file, log.from).unwrap()).unwrap();
    assert_eq!(failure.class, FailureClass::UsageLimit);
    assert_eq!(failure.message, "Slow down");
    assert!(Log::mark(&env, "../s-1").is_none());
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_command_is_read_out_of_kimi_s_text() {
    let failed = "no\nCommand failed with exit code: 2.";
    assert_eq!(printed(failed, true), Some(("no", 2)));
    assert_eq!(
        printed("Command executed successfully.", false),
        Some(("", 0))
    );
    assert_eq!(printed("3 files", false), None);
}

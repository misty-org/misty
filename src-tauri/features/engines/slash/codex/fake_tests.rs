use super::*;

const SCRIPT: &str = r#"#!/bin/sh
D='__DIR__'
case " $* " in *" app-server "*) ;; *) exit 0 ;; esac
echo "$*" >> "$D/argv.log"
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n 's/^{"id":\([0-9]*\),.*/\1/p')
  [ -n "$id" ] || continue
  method=$(printf '%s\n' "$line" | sed -n 's/^{"id":[0-9]*,"jsonrpc":"2.0","method":"\([^"]*\)".*/\1/p')
  file=$(printf '%s' "$method" | tr '/' '_')
  printf '%s\n' "$method" >> "$D/calls.log"
  printf '%s\n' "$line" >> "$D/requests.log"
  echo '{"jsonrpc":"2.0","method":"thread/started","params":{}}'
  echo '{"jsonrpc":"2.0","id":"srv-1","method":"item/tool/requestUserInput","params":{}}'
  if [ -f "$D/$file.once" ]; then
    printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32600,"message":"%s"}}\n' "$id" "$(cat "$D/$file.once")"
    rm "$D/$file.once"
  elif [ -f "$D/$file.err" ]; then
    printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32600,"message":"%s"}}\n' "$id" "$(cat "$D/$file.err")"
  elif [ -f "$D/$file.json" ]; then
    printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$(cat "$D/$file.json")"
  else
    printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id"
  fi
  if [ -f "$D/$file.after" ]; then cat "$D/$file.after"; fi
done
"#;

pub(super) struct Fake {
    _held: parking_lot::MutexGuard<'static, ()>,
    pub(super) dir: tempfile::TempDir,
    db: tempfile::TempDir,
    path: Option<std::ffi::OsString>,
}

impl Fake {
    pub(super) fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let held = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("codex");
        let script = SCRIPT.replace("__DIR__", &dir.path().to_string_lossy());
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var_os("PATH");
        let mut dirs = vec![dir.path().to_path_buf()];
        dirs.extend(std::env::split_paths(path.as_deref().unwrap_or_default()));
        std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());
        Self {
            _held: held,
            dir,
            db: tempfile::tempdir().unwrap(),
            path,
        }
    }

    fn file(method: &str, ending: &str) -> String {
        format!("{}.{ending}", method.replace('/', "_"))
    }

    pub(super) fn answer(&self, method: &str, value: Value) {
        std::fs::write(
            self.dir.path().join(Self::file(method, "json")),
            value.to_string(),
        )
        .unwrap();
    }

    pub(super) fn refuse(&self, method: &str, message: &str) {
        std::fs::write(self.dir.path().join(Self::file(method, "err")), message).unwrap();
    }

    pub(super) fn refuse_once(&self, method: &str, message: &str) {
        std::fs::write(self.dir.path().join(Self::file(method, "once")), message).unwrap();
    }

    pub(super) fn then_notify(&self, method: &str, notes: &[Value]) {
        let text: String = notes.iter().map(|note| format!("{note}\n")).collect();
        std::fs::write(self.dir.path().join(Self::file(method, "after")), text).unwrap();
    }

    pub(super) fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.path().join("calls.log"))
            .unwrap_or_default()
            .lines()
            .filter(|method| *method != "initialize")
            .map(str::to_string)
            .collect()
    }

    pub(super) fn requests(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("requests.log")).unwrap_or_default()
    }

    pub(super) fn context(&self, session: Option<&str>, args: &str) -> Context {
        Context {
            engine: "codex".into(),
            account: "acc".into(),
            conversation: "chat".into(),
            folder: Some(self.dir.path().to_path_buf()),
            session: session.map(str::to_string),
            args: args.into(),
            db: database::store::Store::at(self.db.path().join("misty.db")),
        }
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        match &self.path {
            Some(path) => std::env::set_var("PATH", path),
            None => std::env::remove_var("PATH"),
        }
    }
}

pub(super) fn info(output: Output) -> (String, Vec<Section>) {
    match output {
        Output::Info { title, sections } => (title, sections),
        other => panic!("expected info, got {other:?}"),
    }
}

pub(super) fn notice(output: Output) -> String {
    match output {
        Output::Done { notice } => notice.unwrap_or_default(),
        other => panic!("expected a notice, got {other:?}"),
    }
}

pub(super) fn rows(section: &Section) -> Vec<(String, String)> {
    section
        .rows
        .iter()
        .map(|row| (row.label.clone(), row.value.clone()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn personality_reads_and_writes_codex_config() {
    let fake = Fake::new();
    fake.answer(
        "config/read",
        json!({ "config": { "personality": "friendly" } }),
    );
    let (title, sections) = info(run(fake.context(None, ""), "personality").await.unwrap());
    assert_eq!(title, "Personality");
    assert_eq!(
        rows(&sections[0])[0],
        ("Now".to_string(), "friendly".to_string())
    );
    assert!(fake.dir.path().join("argv.log").exists());

    assert!(run(fake.context(None, "grumpy"), "personality")
        .await
        .is_err());
    assert_eq!(
        notice(
            run(fake.context(None, " Pragmatic "), "personality")
                .await
                .unwrap()
        ),
        "Codex will answer in the pragmatic style from the next message."
    );
    assert!(fake.requests().contains(r#""keyPath":"personality""#));
    assert!(fake.requests().contains(r#""value":"pragmatic""#));

    fake.answer("config/read", json!({ "config": {} }));
    let (_, sections) = info(run(fake.context(None, ""), "personality").await.unwrap());
    assert_eq!(rows(&sections[0])[0].1, "Codex default");
}

#[tokio::test(flavor = "multi_thread")]
async fn experimental_features_page_and_toggle() {
    let fake = Fake::new();
    fake.answer(
        "experimentalFeature/list",
        json!({ "data": [
            { "name": "web_search", "displayName": "Web search", "stage": "beta", "enabled": true, "description": "Search the web." },
            { "name": "old", "stage": "removed" },
            { "name": "plain", "stage": "beta" },
        ]}),
    );
    let (_, sections) = info(run(fake.context(None, ""), "experimental").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [
            (
                "Web search".to_string(),
                "on · web_search · Search the web.".to_string()
            ),
            ("plain".to_string(), "off · plain".to_string()),
        ]
    );
    assert_eq!(
        notice(
            run(fake.context(None, "web_search off"), "experimental")
                .await
                .unwrap()
        ),
        "Turned web_search off. Codex uses it from the next message."
    );
    assert!(fake
        .requests()
        .contains(r#""keyPath":"features.web_search""#));
    assert!(run(fake.context(None, "old on"), "experimental")
        .await
        .is_err());
    assert!(run(fake.context(None, "web_search maybe"), "experimental")
        .await
        .is_err());

    fake.answer("experimentalFeature/list", json!({ "data": [] }));
    assert_eq!(
        notice(run(fake.context(None, ""), "experimental").await.unwrap()),
        "Codex has no experimental features to try."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn status_shows_the_chat_settings_and_account() {
    let fake = Fake::new();
    fake.answer(
        "config/read",
        json!({ "config": { "model": "gpt-5.2-codex", "approval_policy": { "granular": true }, "model_provider": "azure" } }),
    );
    fake.answer(
        "account/read",
        json!({ "account": { "type": "chatgpt", "email": "ana@example.test", "planType": "pro" } }),
    );
    fake.answer(
        "thread/read",
        json!({ "thread": { "name": "Parser", "cwd": "/work" } }),
    );
    let (title, sections) = info(run(fake.context(Some("t-1"), ""), "status").await.unwrap());
    assert_eq!(title, "Codex status");
    assert_eq!(
        rows(&sections[0]),
        [
            ("Thread".to_string(), "t-1".to_string()),
            ("Name".to_string(), "Parser".to_string()),
            ("Folder".to_string(), "/work".to_string()),
        ]
    );
    let settings = rows(&sections[1]);
    assert_eq!(settings[0].1, "gpt-5.2-codex");
    assert_eq!(settings[1].1, "Codex default");
    assert_eq!(settings[3].1, "granular");
    assert_eq!(settings[6].1, "azure");
    assert_eq!(
        rows(&sections[2]),
        [
            ("Signed in".to_string(), "ChatGPT".to_string()),
            ("Email".to_string(), "ana@example.test".to_string()),
            ("Plan".to_string(), "Pro".to_string()),
        ]
    );

    for (account, said) in [
        (json!({ "account": { "type": "apiKey" } }), "API key"),
        (
            json!({ "account": { "type": "amazonBedrock" } }),
            "Amazon Bedrock",
        ),
        (
            json!({ "requiresOpenaiAuth": false }),
            "Not needed for this provider",
        ),
        (json!({}), "No"),
    ] {
        fake.answer("account/read", account);
        let (_, sections) = info(run(fake.context(None, ""), "status").await.unwrap());
        assert_eq!(
            rows(&sections[0]),
            [("Thread".to_string(), "None yet".to_string())]
        );
        assert_eq!(rows(&sections[2])[0].1, said);
    }
    fake.refuse("account/read", "not signed in");
    let (_, sections) = info(run(fake.context(None, ""), "status").await.unwrap());
    assert_eq!(
        rows(&sections[2]),
        [("Account".to_string(), "not signed in".to_string())]
    );
    fake.refuse("config/read", "");
    assert_eq!(
        run(fake.context(None, ""), "status").await.unwrap_err(),
        "Codex refused the request (-32600)."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn usage_shows_limits_and_tokens_in_each_view() {
    let fake = Fake::new();
    fake.answer(
        "account/rateLimits/read",
        json!({
            "rateLimits": {
                "limitId": "codex",
                "primary": { "usedPercent": 41.6, "windowDurationMins": 300 },
                "secondary": { "usedPercent": 10.0, "windowDurationMins": 10080 },
                "planType": "plus",
                "credits": { "hasCredits": true, "balance": "1234.5" },
            },
            "rateLimitsByLimitId": {
                "codex": {},
                "review": { "limitName": "Code review", "primary": { "usedPercent": 3.0, "windowDurationMins": 2880 } },
            },
            "rateLimitResetCredits": { "availableCount": 2 },
        }),
    );
    fake.answer(
        "account/usage/read",
        json!({
            "summary": { "lifetimeTokens": 1234567, "peakDailyTokens": 9000, "currentStreakDays": 3, "longestStreakDays": 9, "longestRunningTurnSec": 3720 },
            "dailyUsageBuckets": [
                { "startDate": "2026-11-23", "tokens": 100 },
                { "startDate": "2026-11-24", "tokens": 200 },
                { "startDate": "2026-11-30", "tokens": 1000 },
                { "startDate": "bad", "tokens": 5 },
            ],
        }),
    );
    let (_, sections) = info(run(fake.context(None, ""), "usage").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [
            ("5-hour".to_string(), "42% used".to_string()),
            ("Weekly".to_string(), "10% used".to_string()),
            ("Code review · 2-day".to_string(), "3% used".to_string()),
            ("Plan".to_string(), "Plus".to_string()),
            ("Credits".to_string(), "1,234.50".to_string()),
            ("Resets available".to_string(), "2".to_string()),
        ]
    );
    assert_eq!(
        sections[0].text.as_deref(),
        Some("Use a reset with /usage reset.")
    );
    assert_eq!(
        rows(&sections[1]),
        [
            ("All time".to_string(), "1,234,567".to_string()),
            ("Busiest day".to_string(), "9,000".to_string()),
            ("Current streak".to_string(), "3 days".to_string()),
            ("Longest streak".to_string(), "9 days".to_string()),
            ("Longest turn".to_string(), "1h 2m".to_string()),
        ]
    );

    let (_, sections) = info(run(fake.context(None, "weekly"), "usage").await.unwrap());
    assert_eq!(sections.len(), 1);
    assert_eq!(
        rows(&sections[0]),
        [
            ("Week of 2026-11-23".to_string(), "300".to_string()),
            ("Week of 2026-11-30".to_string(), "1,000".to_string()),
        ]
    );
    let (_, sections) = info(
        run(fake.context(None, "cumulative"), "usage")
            .await
            .unwrap(),
    );
    assert_eq!(rows(&sections[0]).last().unwrap().1, "1,305");
    let (_, sections) = info(run(fake.context(None, "daily"), "usage").await.unwrap());
    assert_eq!(rows(&sections[0]).len(), 4);
    assert!(run(fake.context(None, "monthly"), "usage").await.is_err());

    fake.answer("account/usage/read", json!({}));
    fake.refuse("account/rateLimits/read", "no limits here");
    let (_, sections) = info(run(fake.context(None, ""), "usage").await.unwrap());
    assert_eq!(sections[0].text.as_deref(), Some("no limits here"));
    assert_eq!(
        sections[1].text.as_deref(),
        Some("Codex reported no token use.")
    );

    for (outcome, said) in [
        ("reset", "Your usage limit was reset."),
        (
            "nothingToReset",
            "Nothing to reset: you're within your limits.",
        ),
        ("noCredit", "You have no usage-limit resets left."),
        ("alreadyRedeemed", "That reset was already used."),
        (
            "other",
            "Codex answered, but didn't say whether the limit was reset.",
        ),
    ] {
        fake.answer(
            "account/rateLimitResetCredit/consume",
            json!({ "outcome": outcome }),
        );
        assert_eq!(
            notice(run(fake.context(None, "reset"), "usage").await.unwrap()),
            said
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn memories_show_and_change_codex_settings_and_the_thread() {
    let fake = Fake::new();
    fake.answer(
        "config/read",
        json!({ "config": { "features": { "memories": true }, "memories": { "use_memories": false } } }),
    );
    let (_, sections) = info(run(fake.context(None, ""), "memories").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [
            ("Memories feature".to_string(), "on".to_string()),
            ("Use memories".to_string(), "off".to_string()),
            ("Make new memories".to_string(), "Codex default".to_string()),
        ]
    );
    assert!(notice(
        run(fake.context(Some("t-1"), "on"), "memories")
            .await
            .unwrap()
    )
    .starts_with("Memories are on"));
    assert!(fake.requests().contains(r#""keyPath":"features.memories""#));
    assert!(fake.calls().contains(&"thread/memoryMode/set".to_string()));

    fake.refuse_once("thread/memoryMode/set", "thread not found");
    assert!(notice(
        run(fake.context(Some("t-1"), "off"), "memories")
            .await
            .unwrap()
    )
    .starts_with("Memories are off"));
    let calls = fake.calls();
    let resumed = calls
        .iter()
        .rposition(|call| call == "thread/resume")
        .unwrap();
    assert_eq!(calls[resumed + 1], "thread/memoryMode/set");

    assert_eq!(
        notice(run(fake.context(None, "reset"), "memories").await.unwrap()),
        "Reset Codex's local memories."
    );
    assert!(run(fake.context(None, "forget"), "memories").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn debug_config_names_every_layer_and_requirement() {
    let fake = Fake::new();
    fake.answer(
        "config/read",
        json!({
            "layers": [
                { "name": { "type": "sessionFlags" } },
                { "name": { "type": "project", "dotCodexFolder": "/work/.codex" }, "disabledReason": "untrusted" },
                { "name": { "type": "user", "file": "~/.codex/config.toml" } },
                { "name": { "type": "mdm", "domain": "com.openai.codex", "key": "config" } },
                { "name": { "type": "" } },
            ],
            "origins": { "model": { "name": { "type": "user", "file": "~/.codex/config.toml" } } },
        }),
    );
    fake.answer(
        "configRequirements/read",
        json!({ "requirements": { "allowedSandboxModes": ["read-only"], "enforced": null } }),
    );
    let (_, sections) = info(run(fake.context(None, ""), "debug-config").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [
            (
                "Launch flags".to_string(),
                "Codex's command line".to_string()
            ),
            (
                "Project".to_string(),
                "/work/.codex · off: untrusted".to_string()
            ),
            ("User".to_string(), "~/.codex/config.toml".to_string()),
            (
                "Managed by MDM".to_string(),
                "com.openai.codex · config".to_string()
            ),
            ("Layer".to_string(), "Layer".to_string()),
        ]
    );
    assert_eq!(
        rows(&sections[1]),
        [("model".to_string(), "~/.codex/config.toml".to_string())]
    );
    assert_eq!(
        rows(&sections[2]),
        [(
            "allowedSandboxModes".to_string(),
            r#"["read-only"]"#.to_string()
        )]
    );

    fake.answer("configRequirements/read", json!({}));
    let (_, sections) = info(run(fake.context(None, ""), "debug-config").await.unwrap());
    assert_eq!(
        sections.last().unwrap().text.as_deref(),
        Some("None: nothing here is managed.")
    );
    fake.refuse("configRequirements/read", "unsupported");
    let (_, sections) = info(run(fake.context(None, ""), "debug-config").await.unwrap());
    assert_eq!(
        sections.last().unwrap().text.as_deref(),
        Some("unsupported")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn hooks_list_each_folders_hooks_and_problems() {
    let fake = Fake::new();
    assert_eq!(
        notice(run(fake.context(None, ""), "hooks").await.unwrap()),
        "Codex has no hooks set up."
    );
    fake.answer(
        "hooks/list",
        json!({ "data": [
            { "cwd": "/work", "hooks": [
                { "eventName": "PreToolUse", "command": "./check.sh", "source": "project", "matcher": "shell" },
                { "eventName": "Stop", "handlerType": "prompt", "source": "user", "enabled": false },
            ], "warnings": ["slow hook"], "errors": [{ "path": "hooks.json", "message": "bad" }] },
            { "cwd": "/empty", "hooks": [] },
        ]}),
    );
    let (_, sections) = info(run(fake.context(None, ""), "hooks").await.unwrap());
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].heading.as_deref(), Some("/work"));
    assert_eq!(
        rows(&sections[0]),
        [
            (
                "PreToolUse".to_string(),
                "./check.sh · project · matches shell".to_string()
            ),
            ("Stop".to_string(), "prompt · user · off".to_string()),
        ]
    );
    assert_eq!(
        sections[0].text.as_deref(),
        Some("- slow hook\n- hooks.json: bad")
    );
}

#[test]
fn numbers_amounts_and_times_read_plainly() {
    assert_eq!(count(-1234567), "-1,234,567");
    assert_eq!(count(999), "999");
    assert_eq!(amount("-0.5"), "-0.50");
    assert_eq!(amount("lots"), "lots");
    assert_eq!(duration(42), "42s");
    assert_eq!(duration(600), "10m");
    assert_eq!(short("  abcdef  ", 4), "abc…");
    assert_eq!(title_case(""), "");
    assert_eq!(split_first("a  b c"), ("a", "b c"));
    assert_eq!(shown(&json!(" ")), None);
    assert_eq!(shown(&json!(3)).as_deref(), Some("3"));
}

#[tokio::test(flavor = "multi_thread")]
async fn thread_commands_need_a_thread_first() {
    let fake = Fake::new();
    for name in [
        "rename",
        "fork",
        "side",
        "btw",
        "archive",
        "approve",
        "delete",
        "goal",
        "ps",
        "stop",
        "agent",
        "subagents",
        "rollout",
    ] {
        assert_eq!(
            notice(run(fake.context(None, "x"), name).await.unwrap()),
            NO_THREAD,
            "{name}"
        );
    }
    assert!(fake.calls().is_empty());
    assert!(run(fake.context(Some("t-1"), " "), "rename").await.is_err());
    assert!(run(fake.context(Some("t-1"), ""), "side").await.is_err());
    assert_eq!(
        notice(run(fake.context(Some("t-1"), ""), "approve").await.unwrap()),
        "Nothing to approve: Codex's auto-review hasn't denied anything in this chat."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn renaming_archiving_and_deleting_reload_a_thread_codex_forgot() {
    let fake = Fake::new();
    match run(fake.context(Some("t-1"), "  Parser fix "), "rename")
        .await
        .unwrap()
    {
        Output::Rename { title } => assert_eq!(title, "Parser fix"),
        other => panic!("{other:?}"),
    }
    assert_eq!(fake.calls(), ["thread/name/set"]);

    fake.refuse_once("thread/archive", "thread not loaded");
    assert_eq!(
        notice(run(fake.context(Some("t-1"), ""), "archive").await.unwrap()),
        "Archived this Codex thread."
    );
    assert_eq!(
        fake.calls()[1..],
        ["thread/archive", "thread/resume", "thread/archive"]
    );
    assert!(
        notice(run(fake.context(Some("t-1"), ""), "delete").await.unwrap())
            .starts_with("Deleted this Codex thread")
    );
    fake.refuse("thread/delete", "permission denied");
    assert_eq!(
        run(fake.context(Some("t-1"), ""), "delete")
            .await
            .unwrap_err(),
        "permission denied"
    );
    assert_eq!(
        notice(run(fake.context(Some("t-1"), ""), "stop").await.unwrap()),
        "Stopped all background terminals."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn forking_hands_back_the_new_thread_and_the_prompt() {
    let fake = Fake::new();
    fake.answer(
        "thread/fork",
        json!({ "thread": { "id": "t-2", "name": "Copy" } }),
    );
    match run(fake.context(Some("t-1"), " go on "), "fork")
        .await
        .unwrap()
    {
        Output::Fork {
            session,
            title,
            prompt,
        } => {
            assert_eq!(session, "t-2");
            assert_eq!(title.as_deref(), Some("Copy"));
            assert_eq!(prompt.as_deref(), Some("go on"));
        }
        other => panic!("{other:?}"),
    }
    fake.answer("thread/fork", json!({ "thread": {} }));
    assert_eq!(
        run(fake.context(Some("t-1"), ""), "fork")
            .await
            .unwrap_err(),
        "Codex made no thread for the fork."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_side_question_runs_in_a_throwaway_thread_and_returns_its_answer() {
    let fake = Fake::new();
    fake.answer("thread/fork", json!({ "thread": { "id": "side-1" } }));
    fake.then_notify(
        "turn/start",
        &[
            json!({ "jsonrpc": "2.0", "method": "item/completed", "params": { "threadId": "other", "item": { "type": "agentMessage", "text": "wrong" } } }),
            json!({ "jsonrpc": "2.0", "method": "item/completed", "params": { "threadId": "side-1", "item": { "type": "reasoning", "text": "hmm" } } }),
            json!({ "jsonrpc": "2.0", "method": "item/completed", "params": { "threadId": "side-1", "item": { "type": "agentMessage", "text": "It is 42." } } }),
            json!({ "jsonrpc": "2.0", "method": "turn/completed", "params": { "threadId": "side-1", "turn": { "status": "completed" } } }),
        ],
    );
    let (title, sections) = info(
        run(fake.context(Some("t-1"), "what is it?"), "btw")
            .await
            .unwrap(),
    );
    assert_eq!(title, "Side question");
    assert_eq!(sections[0].heading.as_deref(), Some("what is it?"));
    assert_eq!(sections[0].text.as_deref(), Some("It is 42."));
    assert!(fake.requests().contains(r#""ephemeral":true"#));

    fake.then_notify(
        "turn/start",
        &[json!({ "jsonrpc": "2.0", "method": "turn/completed", "params": { "threadId": "side-1", "turn": { "status": "failed", "error": { "message": "quota" } } } })],
    );
    assert_eq!(
        run(fake.context(Some("t-1"), "again?"), "side")
            .await
            .unwrap_err(),
        "quota"
    );
    fake.then_notify(
        "turn/start",
        &[json!({ "jsonrpc": "2.0", "method": "turn/completed", "params": { "threadId": "side-1", "turn": { "status": "completed" } } })],
    );
    assert_eq!(
        run(fake.context(Some("t-1"), "silent?"), "side")
            .await
            .unwrap_err(),
        "Codex finished without an answer."
    );
    fake.answer("thread/fork", json!({}));
    assert_eq!(
        run(fake.context(Some("t-1"), "q"), "side")
            .await
            .unwrap_err(),
        "Codex made no thread for the side question."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn goals_are_read_set_paused_and_cleared() {
    let fake = Fake::new();
    fake.answer(
        "thread/goal/get",
        json!({ "goal": { "objective": "Ship it", "status": "active", "timeUsedSeconds": 7260, "tokensUsed": 12000, "tokenBudget": 50000 } }),
    );
    let (_, sections) = info(run(fake.context(Some("t-1"), ""), "goal").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [
            ("Objective".to_string(), "Ship it".to_string()),
            ("Status".to_string(), "active".to_string()),
            ("Time used".to_string(), "2h 1m".to_string()),
            ("Tokens used".to_string(), "12,000 of 50,000".to_string()),
        ]
    );
    fake.answer(
        "thread/goal/set",
        json!({ "goal": { "objective": "x", "tokensUsed": 5 } }),
    );
    for args in ["pause", "resume", "Write the docs"] {
        let (_, sections) = info(run(fake.context(Some("t-1"), args), "goal").await.unwrap());
        assert_eq!(rows(&sections[0])[1].1, "unknown");
        assert_eq!(rows(&sections[0])[2].1, "5");
    }
    let requests = fake.requests();
    assert!(requests.contains(r#""status":"paused""#));
    assert!(requests.contains(r#""status":"active""#));
    assert!(requests.contains(r#""objective":"Write the docs""#));
    assert_eq!(
        notice(
            run(fake.context(Some("t-1"), "clear"), "goal")
                .await
                .unwrap()
        ),
        "Cleared the goal."
    );
    fake.answer("thread/goal/get", json!({ "goal": null }));
    assert!(
        notice(run(fake.context(Some("t-1"), ""), "goal").await.unwrap())
            .starts_with("No goal is set.")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn background_terminals_subagents_and_the_rollout_are_listed() {
    let fake = Fake::new();
    assert_eq!(
        notice(run(fake.context(Some("t-1"), ""), "ps").await.unwrap()),
        "No background terminals are running."
    );
    fake.answer(
        "thread/backgroundTerminals/list",
        json!({ "data": [{ "command": "npm run dev", "cwd": "/work", "osPid": 4242 }, { "cwd": "/x" }] }),
    );
    let (_, sections) = info(run(fake.context(Some("t-1"), ""), "ps").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [
            ("npm run dev".to_string(), "/work · pid 4242".to_string()),
            ("terminal".to_string(), "/x".to_string()),
        ]
    );

    assert_eq!(
        notice(run(fake.context(Some("t-1"), ""), "agent").await.unwrap()),
        "This chat has no subagent threads."
    );
    fake.answer(
        "thread/list",
        json!({ "data": [
            { "agentNickname": "Scout", "agentRole": "explorer", "preview": "Looking at the parser" },
            { "id": "t-9" },
        ]}),
    );
    let (_, sections) = info(
        run(fake.context(Some("t-1"), ""), "subagents")
            .await
            .unwrap(),
    );
    assert_eq!(
        rows(&sections[0]),
        [
            (
                "Scout".to_string(),
                "explorer · Looking at the parser".to_string()
            ),
            ("t-9".to_string(), String::new()),
        ]
    );

    assert!(
        notice(run(fake.context(Some("t-1"), ""), "rollout").await.unwrap())
            .starts_with("Codex hasn't written")
    );
    fake.answer(
        "thread/read",
        json!({ "thread": { "path": "/home/.codex/sessions/r.jsonl" } }),
    );
    let (_, sections) = info(run(fake.context(Some("t-1"), ""), "rollout").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [(
            "File".to_string(),
            "/home/.codex/sessions/r.jsonl".to_string()
        )]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_lists_servers_briefly_or_with_every_tool() {
    let fake = Fake::new();
    assert_eq!(
        notice(run(fake.context(None, ""), "mcp").await.unwrap()),
        "Codex has no MCP servers set up."
    );
    fake.answer(
        "mcpServerStatus/list",
        json!({ "data": [
            { "name": "github", "authStatus": "oAuth", "serverInfo": { "version": "1.2" }, "resources": [{}, {}],
              "tools": { "search": { "description": "Search code\nmore" }, "issues": {} } },
            { "name": "files", "authStatus": "notLoggedIn", "tools": {} },
            { "name": "odd" },
        ]}),
    );
    let (_, sections) = info(run(fake.context(Some("t-1"), ""), "mcp").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [
            ("github".to_string(), "signed in · 2 tools".to_string()),
            ("files".to_string(), "signed out · 0 tools".to_string()),
            ("odd".to_string(), "unknown · 0 tools".to_string()),
        ]
    );
    assert!(fake.requests().contains(r#""threadId":"t-1""#));

    let (_, sections) = info(run(fake.context(None, "verbose"), "mcp").await.unwrap());
    assert_eq!(sections[0].heading.as_deref(), Some("github"));
    assert_eq!(
        rows(&sections[0]),
        [
            ("Sign-in".to_string(), "signed in".to_string()),
            ("Version".to_string(), "1.2".to_string()),
            ("Resources".to_string(), "2".to_string()),
            ("issues".to_string(), String::new()),
            ("search".to_string(), "Search code".to_string()),
        ]
    );
    assert!(fake.requests().contains(r#""detail":"full""#));

    assert_eq!(
        notice(run(fake.context(None, "reload"), "mcp").await.unwrap()),
        "Reloaded the MCP servers from Codex's config."
    );
    assert!(run(fake.context(None, "login"), "mcp").await.is_err());
    assert!(run(fake.context(None, "restart"), "mcp").await.is_err());
    assert_eq!(
        run(fake.context(None, "login github"), "mcp")
            .await
            .unwrap_err(),
        "Codex gave no sign-in page for this server."
    );
    fake.answer(
        "mcpServer/oauth/login",
        json!({ "authorizationUrl": "https://auth.test/start" }),
    );
    match run(fake.context(None, "login github"), "mcp")
        .await
        .unwrap()
    {
        Output::Open { target } => assert_eq!(target, "url:https://auth.test/start"),
        other => panic!("{other:?}"),
    }
    fake.refuse("mcpServer/oauth/login", "no such server");
    assert_eq!(
        run(fake.context(None, "login nope"), "mcp")
            .await
            .unwrap_err(),
        "no such server"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn apps_list_what_is_installed_and_callable() {
    let fake = Fake::new();
    let (_, sections) = info(run(fake.context(None, ""), "apps").await.unwrap());
    assert!(sections[0]
        .text
        .as_deref()
        .unwrap()
        .starts_with("No apps are installed."));
    fake.answer(
        "app/installed",
        json!({ "apps": [
            { "runtimeName": "Figma", "enabled": true, "callable": true },
            { "id": "linear", "enabled": false },
            { "id": "notion", "callable": false },
        ]}),
    );
    let (_, sections) = info(run(fake.context(None, ""), "apps").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [
            ("Figma".to_string(), "on".to_string()),
            ("linear".to_string(), "off".to_string()),
            ("notion".to_string(), "on, not callable".to_string()),
        ]
    );
}

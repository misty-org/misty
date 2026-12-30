#![allow(clippy::disallowed_methods)]

use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::Mutex;

use serde_json::{json, Value};

use super::claude::{ClaudeFailure, ClaudeLimits, ClaudeSource};
use super::codex::{BoxFuture, CodexFailure, CodexSource};
use super::store::Store;
use super::*;

struct FakeClaude {
    answers: Mutex<Vec<Result<ClaudeLimits, ClaudeFailure>>>,
    calls: AtomicUsize,
}

impl FakeClaude {
    fn new(answers: Vec<Result<ClaudeLimits, ClaudeFailure>>) -> Self {
        Self {
            answers: Mutex::new(answers),
            calls: AtomicUsize::new(0),
        }
    }

    fn no_credentials() -> Self {
        Self::new(vec![Err(ClaudeFailure::NoCredentials)])
    }
}

impl ClaudeSource for FakeClaude {
    fn read_rate_limits(&self) -> BoxFuture<'_, Result<ClaudeLimits, ClaudeFailure>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut answers = self.answers.lock().unwrap();
        let answer = if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers[0].clone()
        };
        Box::pin(async move {
            tokio::task::yield_now().await;
            answer
        })
    }
}

struct FakeCodex {
    answers: Mutex<Vec<Result<Value, CodexFailure>>>,
    calls: AtomicUsize,
}

impl FakeCodex {
    fn new(answers: Vec<Result<Value, CodexFailure>>) -> Self {
        Self {
            answers: Mutex::new(answers),
            calls: AtomicUsize::new(0),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl CodexSource for FakeCodex {
    fn read_rate_limits(&self) -> BoxFuture<'_, Result<Value, CodexFailure>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut answers = self.answers.lock().unwrap();
        let answer = if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers[0].clone()
        };
        Box::pin(async move {
            tokio::task::yield_now().await;
            answer
        })
    }
}

struct FakeHttp {
    answers: Mutex<std::collections::HashMap<ProviderId, Result<HttpLimits, HttpProviderFailure>>>,
}

impl FakeHttp {
    fn empty() -> Self {
        Self {
            answers: Mutex::new(std::collections::HashMap::new()),
        }
    }

    fn with(provider: ProviderId, answer: Result<HttpLimits, HttpProviderFailure>) -> Self {
        let mut map = std::collections::HashMap::new();
        map.insert(provider, answer);
        Self {
            answers: Mutex::new(map),
        }
    }
}

impl HttpProviderSource for FakeHttp {
    fn read_rate_limits(
        &self,
        provider: ProviderId,
    ) -> BoxFuture<'_, Result<HttpLimits, HttpProviderFailure>> {
        let answer = self
            .answers
            .lock()
            .unwrap()
            .get(&provider)
            .cloned()
            .unwrap_or(Err(HttpProviderFailure::NoCredentials(None)));
        Box::pin(async move {
            tokio::task::yield_now().await;
            answer
        })
    }
}

struct Harness {
    claude: FakeClaude,
    codex: FakeCodex,
    http: FakeHttp,
    store: Store,
    clock: AtomicI64,
}

const T0: i64 = 1_790_000_000_000;

impl Harness {
    fn new(answers: Vec<Result<Value, CodexFailure>>) -> Self {
        Self::with_claude(FakeClaude::no_credentials(), answers)
    }

    fn with_claude(claude: FakeClaude, answers: Vec<Result<Value, CodexFailure>>) -> Self {
        Self {
            claude,
            codex: FakeCodex::new(answers),
            http: FakeHttp::empty(),
            store: Store::new(false),
            clock: AtomicI64::new(T0),
        }
    }

    fn with_http(http: FakeHttp) -> Self {
        Self {
            claude: FakeClaude::no_credentials(),
            codex: FakeCodex::new(vec![Err(CodexFailure::NotInstalled)]),
            http,
            store: Store::new(false),
            clock: AtomicI64::new(T0),
        }
    }

    fn at(&self, now: i64) -> &Self {
        self.clock.store(now, Ordering::SeqCst);
        self
    }

    async fn get(&self, ids: &[ProviderId], refresh: bool) -> LimitsResponse {
        let now = || self.clock.load(Ordering::SeqCst);
        let env = Env {
            claude: &self.claude,
            codex: &self.codex,
            http: &self.http,
            fetch_codex_reset_fallback: false,
            now: &now,
        };
        lookup(&env, &self.store, ids, refresh).await
    }

    async fn codex(&self, refresh: bool) -> ProviderLimits {
        self.get(&[ProviderId::Codex], refresh)
            .await
            .providers
            .remove(0)
    }
}

fn codex_body() -> Value {
    json!({ "rateLimits": {
        "limitId": "codex", "planType": "plus",
        "primary": { "usedPercent": 30, "windowDurationMins": 300, "resetsAt": 1_790_010_000 },
        "secondary": { "usedPercent": 60, "windowDurationMins": 10080, "resetsAt": 1_790_500_000 }
    }})
}

fn window_ids(result: &ProviderLimits) -> Vec<&str> {
    result.windows.iter().map(|w| w.id.as_str()).collect()
}

#[tokio::test]
async fn codex_ok_maps_plan_and_windows() {
    let harness = Harness::new(vec![Ok(codex_body())]);
    let result = harness.codex(false).await;
    assert_eq!(result.status, "ok");
    assert_eq!(result.plan.as_deref(), Some("Plus"));
    assert_eq!(window_ids(&result), ["session", "weekly"]);
    assert_eq!(result.fetched_at, Some(T0));
    assert_eq!(result.source, "codex app-server");
}

#[tokio::test]
async fn codex_failures_map_to_statuses() {
    for (failure, status) in [
        (CodexFailure::NotInstalled, "notInstalled"),
        (CodexFailure::SignedOut, "signedOut"),
        (CodexFailure::Offline(None), "offline"),
        (CodexFailure::Error("boom".into()), "error"),
    ] {
        let harness = Harness::new(vec![Err(failure)]);
        let result = harness.codex(false).await;
        assert_eq!(result.status, status);
        assert!(result.windows.is_empty());
    }
    let harness = Harness::new(vec![Ok(json!({ "nothing": true }))]);
    let result = harness.codex(false).await;
    assert_eq!(
        (result.status.as_str(), result.error.as_deref()),
        ("error", Some("unexpected answer"))
    );
}

#[tokio::test]
async fn failures_keep_last_good_data() {
    let harness = Harness::new(vec![
        Ok(codex_body()),
        Err(CodexFailure::Offline(None)),
        Err(CodexFailure::Error("bad".into())),
    ]);
    assert_eq!(harness.codex(false).await.status, "ok");
    let offline = harness.at(T0 + CACHE_TTL_MS).codex(false).await;
    assert_eq!(offline.status, "offline");
    assert_eq!(window_ids(&offline), ["session", "weekly"]);
    assert_eq!(
        offline.fetched_at,
        Some(T0),
        "stale data keeps its own time"
    );
    let error = harness.at(T0 + 2 * CACHE_TTL_MS).codex(false).await;
    assert_eq!(error.status, "error");
    assert_eq!(error.error.as_deref(), Some("bad"));
    assert_eq!(error.plan.as_deref(), Some("Plus"));
}

#[tokio::test]
async fn cache_ttl_and_refresh() {
    let harness = Harness::new(vec![Ok(codex_body())]);
    harness.codex(false).await;
    harness.at(T0 + CACHE_TTL_MS - 1).codex(false).await;
    assert_eq!(harness.codex.calls(), 1, "inside the TTL");
    harness
        .at(T0 + REFRESH_MIN_INTERVAL_MS - 1)
        .codex(true)
        .await;
    assert_eq!(
        harness.codex.calls(),
        1,
        "refresh reuses a very fresh answer"
    );
    harness.at(T0 + REFRESH_MIN_INTERVAL_MS).codex(true).await;
    assert_eq!(harness.codex.calls(), 2);
    harness
        .at(T0 + REFRESH_MIN_INTERVAL_MS + CACHE_TTL_MS)
        .codex(false)
        .await;
    assert_eq!(harness.codex.calls(), 3, "TTL passed");
}

#[tokio::test]
async fn concurrent_callers_share_one_start() {
    let harness = Harness::new(vec![Ok(codex_body())]);
    let (a, b) = tokio::join!(harness.codex(false), harness.codex(false));
    assert_eq!(a, b);
    assert_eq!(harness.codex.calls(), 1);
}

#[tokio::test]
async fn claude_comes_from_its_runs_without_starting_anything() {
    let harness = Harness::new(vec![Err(CodexFailure::NotInstalled)]);
    let before = harness
        .get(&[ProviderId::Claude], false)
        .await
        .providers
        .remove(0);
    assert_eq!(before.status, "noData");
    record_claude_into(
        &harness.store,
        &json!({ "type": "rate_limit_event", "rate_limit_info": {
            "status": "allowed", "rateLimitType": "five_hour", "utilization": 0.4,
            "resetsAt": 1_790_010_000 } }),
        T0,
    );
    record_claude_into(
        &harness.store,
        &json!({ "type": "rate_limit_event", "rate_limit_info": {
            "status": "allowed_warning", "rateLimitType": "seven_day", "utilization": 0.9,
            "resetsAt": 1_790_500_000, "isUsingOverage": false } }),
        T0 + 5,
    );
    let after = harness
        .get(&[ProviderId::Claude], false)
        .await
        .providers
        .remove(0);
    assert_eq!(after.status, "ok");
    assert_eq!(window_ids(&after), ["five_hour", "seven_day"]);
    assert_eq!(after.windows[0].used_percent, 40.0);
    assert_eq!(after.fetched_at, Some(T0 + 5));
    assert_eq!(after.source, "Claude Code runs");
    assert_eq!(harness.codex.calls(), 0);
}

#[tokio::test]
async fn codex_updates_merge_into_the_last_read() {
    let harness = Harness::new(vec![Ok(codex_body())]);
    harness.codex(false).await;
    record_codex_into(
        &harness.store,
        &json!({ "rateLimits": { "planType": null,
            "primary": { "usedPercent": 35, "windowDurationMins": 300, "resetsAt": 1_790_010_000 },
            "secondary": null } }),
        T0 + 10,
    );
    let cached = cached_from(&harness.store);
    let codex = cached.providers.iter().find(|p| p.id == "codex").unwrap();
    assert_eq!(window_ids(codex), ["session", "weekly"]);
    assert_eq!(codex.windows[0].used_percent, 35.0);
    assert_eq!(
        codex.windows[1].used_percent, 60.0,
        "the other window is kept"
    );
    assert_eq!(
        codex.plan.as_deref(),
        Some("Plus"),
        "a missing plan keeps the last one"
    );
}

#[test]
fn passive_snapshots_read_cli_events_without_fetching() {
    let harness = Harness::new(vec![Ok(codex_body())]);
    let initial = cached_from(&harness.store);
    assert_eq!(initial.providers.len(), ProviderId::COUNT);
    assert!(initial.providers.iter().all(|row| row.status == "noData"));
    record_codex_into(
        &harness.store,
        &json!({ "rateLimits": {
            "primary": { "usedPercent": 35, "windowDurationMins": 300 }
        } }),
        T0,
    );
    let cached = cached_from(&harness.store);
    let codex = cached.providers.iter().find(|p| p.id == "codex").unwrap();
    assert_eq!(codex.windows[0].used_percent, 35.0);
    assert_eq!(harness.codex.calls(), 0);
}

#[tokio::test]
async fn providers_keep_order_and_fail_independently() {
    let harness = Harness::new(vec![Err(CodexFailure::Offline(Some(
        "Could not reach proxy http://127.0.0.1:7890. Check Settings → Network.".into(),
    )))]);
    let response = harness
        .get(&[ProviderId::Codex, ProviderId::Claude], false)
        .await;
    let ids: Vec<&str> = response.providers.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["codex", "claude"]);
    assert_eq!(response.providers[0].status, "offline");
    assert_eq!(
        response.providers[0].error.as_deref(),
        Some("Could not reach proxy http://127.0.0.1:7890. Check Settings → Network.")
    );
    assert_eq!(response.providers[1].status, "noData");
}

#[tokio::test]
async fn active_claude_oauth_fetches_and_persists_limits() {
    let claude = FakeClaude::new(vec![Ok(ClaudeLimits {
        plan: Some("Max 20x".into()),
        windows: vec![LimitWindow {
            id: "five_hour".into(),
            kind: KIND_SESSION.into(),
            label: None,
            used_percent: 42.0,
            window_seconds: Some(SESSION_WINDOW_SECONDS),
            resets_at: Some(T0 + 3_600_000),
            status: None,
        }],
        using_overage: Some(true),
    })]);
    let harness = Harness::with_claude(claude, vec![Err(CodexFailure::NotInstalled)]);
    let row = harness
        .get(&[ProviderId::Claude], false)
        .await
        .providers
        .remove(0);
    assert_eq!(row.status, "ok");
    assert_eq!(row.plan.as_deref(), Some("Max 20x"));
    assert_eq!(row.windows[0].used_percent, 42.0);
    assert_eq!(row.using_overage, Some(true));
    assert_eq!(row.source, "Claude OAuth");
}

#[tokio::test]
async fn persists_grok_and_agy_snapshots_across_restart() {
    let home = std::env::temp_dir().join(format!(
        "misty-usage-cli-persist-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&home).unwrap();
    let _guard = crate::config::support::TestHome::set(&home);
    let first = Store::new(true);
    let good = GoodData {
        plan: Some("Pro".into()),
        windows: vec![LimitWindow {
            id: "weekly".into(),
            kind: KIND_WEEKLY.into(),
            label: Some("Weekly".into()),
            used_percent: 33.0,
            window_seconds: Some(WEEKLY_WINDOW_SECONDS),
            resets_at: None,
            status: None,
        }],
        credits: None,
        using_overage: None,
        reset_credits: None,
        fetched_at: T0,
    };
    first.replace_key("grok", &good);
    first.replace_key("agy", &good);
    let restarted = Store::new(true);
    assert_eq!(
        restarted.last_good_key("grok").unwrap().windows[0].used_percent,
        33.0
    );
    assert_eq!(
        restarted.last_good_key("agy").unwrap().plan.as_deref(),
        Some("Pro")
    );
    drop(_guard);
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn persists_last_good_and_serves_it_after_restart() {
    let home = std::env::temp_dir().join(format!("misty-usage-limits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let _guard = crate::config::support::TestHome::set(&home);
    let first = Store::new(true);
    record_claude_into(
        &first,
        &json!({ "rate_limit_info": { "status": "rejected", "rateLimitType": "five_hour",
                                      "resetsAt": 1_790_010_000 } }),
        T0,
    );
    let restarted = Store::new(true);
    let good = restarted.last_good(ProviderId::Claude).expect("kept");
    assert_eq!(good.windows[0].used_percent, 100.0);
    assert_eq!(good.windows[0].status.as_deref(), Some("rejected"));
    drop(_guard);
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn serialized_output_carries_no_account_details() {
    let harness = Harness::new(vec![Ok(json!({ "rateLimits": {
        "planType": "pro", "email": "person@example.com", "accessToken": "tok",
        "primary": { "usedPercent": 1, "windowDurationMins": 300 }
    }}))]);
    let text = serde_json::to_string(&harness.codex(false).await).unwrap();
    assert!(!text.contains("person@example.com"));
    assert!(!text.contains("tok\""));
}

#[test]
fn resolve_ids_defaults_dedupes_and_rejects_unknown() {
    assert_eq!(resolve_ids(None).unwrap(), ProviderId::ALL.to_vec());
    assert_eq!(
        resolve_ids(Some(vec![
            "codex".into(),
            " codex ".into(),
            "claude".into(),
            "kilocode".into(),
            "hf".into(),
        ]))
        .unwrap(),
        vec![
            ProviderId::Codex,
            ProviderId::Claude,
            ProviderId::Kilo,
            ProviderId::HuggingFace
        ]
    );
    let error = resolve_ids(Some(vec!["x".repeat(100)])).unwrap_err();
    assert!(error.len() < 100);
}

#[tokio::test]
async fn http_provider_fetches_persists_and_surfaces_no_credentials() {
    let harness = Harness::with_http(FakeHttp::with(
        ProviderId::Kimi,
        Ok(HttpLimits {
            plan: Some("Advanced".into()),
            windows: vec![LimitWindow {
                id: "five_hour".into(),
                kind: KIND_SESSION.into(),
                label: Some("5-hour".into()),
                used_percent: 87.0,
                window_seconds: Some(SESSION_WINDOW_SECONDS),
                resets_at: Some(T0 + 3_600_000),
                status: None,
            }],
            credits: None,
            using_overage: None,
            source: "Kimi Code API",
        }),
    ));
    let response = harness
        .get(&[ProviderId::Kimi, ProviderId::Cursor], false)
        .await;
    assert_eq!(response.providers[0].id, "kimi");
    assert_eq!(response.providers[0].status, "ok");
    assert_eq!(response.providers[0].windows[0].used_percent, 87.0);
    assert_eq!(response.providers[1].id, "cursor");
    assert_eq!(response.providers[1].status, "noData");
}

#[test]
fn title_case_labels() {
    assert_eq!(title_case("plus").as_deref(), Some("Plus"));
    assert_eq!(title_case("pro_lite").as_deref(), Some("Pro Lite"));
    assert_eq!(title_case("free").as_deref(), Some("Free"));
    assert_eq!(title_case("unknown"), None);
    assert_eq!(title_case(""), None);
}

#[test]
fn public_get_future_is_send() {
    fn assert_send<T: Send>(_: &T) {}
    let future = get(None, false);
    assert_send(&future);
}

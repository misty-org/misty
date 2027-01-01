use super::*;
use std::{
    ffi::OsString,
    panic::{self, AssertUnwindSafe},
    path::Path,
};

use crate::test_support::{self, Fake};

fn with_env<T>(values: &[(&str, Option<&str>)], run: impl FnOnce() -> T) -> T {
    test_support::fake_tools();
    let _guard = test_support::env_lock();
    let previous: Vec<(String, Option<OsString>)> = values
        .iter()
        .map(|(name, _)| (name.to_string(), env::var_os(name)))
        .collect();
    for (name, value) in values {
        match value {
            Some(value) => env::set_var(name, value),
            None => env::remove_var(name),
        }
    }
    let result = panic::catch_unwind(AssertUnwindSafe(run));
    for (name, value) in previous {
        match value {
            Some(value) => env::set_var(name, value),
            None => env::remove_var(name),
        }
    }
    result.unwrap_or_else(|failure| panic::resume_unwind(failure))
}

fn workspace(root: &Path) -> Workspace {
    Workspace {
        root: root.to_path_buf(),
        misty: root.to_path_buf(),
        server: root.to_path_buf(),
        website: root.to_path_buf(),
        features: root.join("desktop/src/features"),
        cli: root.join("cli"),
        cloud: root.to_path_buf(),
    }
}

fn error(result: Result<()>) -> String {
    format!("{:#}", result.unwrap_err())
}

const HEALTHY: &str = r#"{"Service":"postgres","State":"running","Health":"healthy","Publishers":[{"PublishedPort":5435}]}
{"Service":"misty-api","State":"running","Health":"healthy","Publishers":[{"PublishedPort":8081}]}
{"Service":"tunnel","State":"running","Health":"healthy"}
{"Service":"setup","State":"exited","ExitCode":0}
"#;

fn configured(workspace: &Workspace) {
    environment::configure_for_tests(workspace);
}

#[test]
fn occupied_port_is_reported_before_startup() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    assert!(check_available_port(port).is_err());
    drop(listener);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while check_available_port(port).is_err() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(check_available_port(port).is_ok());
}

#[test]
fn health_rejects_failed_migrations_and_unhealthy_services() {
    let mut rows = vec![
        json!({"Service":"postgres","State":"running","Health":"healthy"}),
        json!({"Service":"misty-api","State":"running","Health":"healthy"}),
        json!({"Service":"tunnel","State":"running","Health":"healthy"}),
        json!({"Service":"setup","State":"exited","ExitCode":0}),
    ];
    assert!(validate_health(&rows).is_ok());
    assert!(validate_health(&rows[..2]).is_err());
    rows[3]["ExitCode"] = json!(1);
    assert!(validate_health(&rows).is_err());
    rows[3]["ExitCode"] = json!(0);
    rows[1]["Health"] = json!("unhealthy");
    assert!(validate_health(&rows).is_err());
    assert!(validate_health(&[]).is_err());
}

#[test]
fn development_commands_select_the_explicit_compose_file() {
    let up = development_up_command(true).display();
    assert!(!up.contains("--env-file"));
    assert!(up.ends_with("--file compose.dev.yml up --build --remove-orphans --detach"));
    let up_without_build = development_up_command(false).display();
    assert!(up_without_build.ends_with("--file compose.dev.yml up --remove-orphans --detach"));
    let down = development_down_command(true).display();
    assert!(down.ends_with("--file compose.dev.yml down --volumes --remove-orphans"));
    let logs = development_compose().args(["logs", "--follow"]).display();
    assert!(logs.ends_with("--file compose.dev.yml logs --follow"));
    assert!(development_tunnel_connection_command()
        .display()
        .contains("cloudflared_tunnel_ha_connections"));
    assert!(!development_tunnel_connection_command()
        .display()
        .contains("tunnel-url"));
}

#[test]
fn development_api_url_uses_the_static_tunnel_hostname_by_default() {
    with_env(&[("MISTY_URL", None)], || {
        assert!(env::var("MISTY_URL").is_err());
        assert_eq!(development_tunnel_hostname(), "");
    });
}

#[test]
fn required_values_must_be_present_and_not_blank() {
    let values = BTreeMap::from([
        ("A".to_string(), "1".to_string()),
        ("B".to_string(), "  ".to_string()),
    ]);
    assert_eq!(required_map_value(&values, "A").unwrap(), "1");
    assert!(required_map_value(&values, "B").is_err());
    assert!(required_map_value(&values, "C").is_err());
    with_env(
        &[
            ("MISTY_TEST_REQUIRED", Some(" value ")),
            ("MISTY_TEST_EMPTY", Some(" ")),
        ],
        || {
            assert_eq!(
                required_environment("MISTY_TEST_REQUIRED").unwrap(),
                "value"
            );
            assert!(required_environment("MISTY_TEST_EMPTY").is_err());
        },
    );
}

#[test]
fn r2_cors_is_a_dry_run_until_applied() {
    let fake = Fake::new();
    let workspace = workspace(&fake.root);
    let run = |apply: bool| {
        with_env(
            &[
                ("R2_BUCKET", Some("misty-library")),
                ("CLOUDFLARE_API_TOKEN", None),
                ("CLOUDFLARE_ACCOUNT_ID", None),
                ("R2_ENDPOINT", None),
            ],
            || configure_r2_cors(&workspace, apply),
        )
    };
    run(false).unwrap();
    assert!(error(run(true)).contains("CLOUDFLARE_API_TOKEN"));
    environment::set(&workspace, "CLOUDFLARE_API_TOKEN", "token").unwrap();
    assert!(error(run(true)).contains("R2_ENDPOINT"));
    environment::set(
        &workspace,
        "R2_ENDPOINT",
        "https://0123456789abcdef0123456789abcdef.r2.cloudflarestorage.com",
    )
    .unwrap();
    assert!(error(run(true)).contains("Cloudflare response"));
}

#[test]
fn the_tunnel_answers_once_cloudflared_is_connected_and_dns_is_published() {
    let fake = Fake::new();
    let workspace = workspace(&fake.root);
    fake.answer("dig", "cname.example.\n203.0.113.7\n");
    with_env(&[("MISTY_URL", Some("api.example.com"))], || {
        assert_eq!(development_api_url(), "https://api.example.com/v1");
        assert_eq!(
            ensure_active_development_api_url(&workspace).unwrap(),
            "https://api.example.com/v1"
        );
        url(&workspace).unwrap();
    });
    assert!(fake.called("dig +short +time=1 +tries=1 api.example.com A"));
    with_env(&[("MISTY_URL", Some(" "))], || {
        assert!(error(url(&workspace)).contains("misty dev setup cloudflare"));
    });

    fake.answer("dig", "cname.example.\n");
    assert!(error(development_tunnel_dns_is_published(
        &workspace,
        "https://api.example.com/v1"
    ))
    .contains("not published"));
    assert!(development_tunnel_dns_is_published(&workspace, "not a url").is_err());
    assert!(development_tunnel_dns_is_published(&workspace, "data:text").is_err());
    fake.fail("dig", 9);
    assert!(error(development_tunnel_dns_is_published(
        &workspace,
        "https://api.example.com/v1"
    ))
    .contains("DNS resolver"));
}

#[test]
fn status_and_health_read_compose_in_either_format() {
    let fake = Fake::new();
    let workspace = workspace(&fake.root);
    fake.answer("docker-compose---file", HEALTHY);
    assert_eq!(container_status(&workspace).unwrap().len(), 4);
    status(&workspace).unwrap();
    health(&workspace).unwrap();
    fake.answer(
        "docker-compose---file",
        r#"[{"Service":"tunnel","State":"restarting"}]"#,
    );
    assert_eq!(container_status(&workspace).unwrap().len(), 1);
    status(&workspace).unwrap();
    assert!(health(&workspace).is_err());
    fake.answer("docker-compose---file", "");
    status(&workspace).unwrap();
    fake.answer("docker-compose---file", "not json\n");
    assert!(status(&workspace).is_err());
    assert!(fake.called("docker compose --file compose.dev.yml ps --all --format json"));
}

#[test]
fn health_refuses_restarting_services() {
    let mut rows: Vec<serde_json::Value> = HEALTHY
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    rows.push(json!({"Service":"backups","State":"restarting"}));
    assert!(validate_health(&rows).is_err());
    assert!(check_available_port(0).is_err());
}

#[test]
fn ports_skip_the_ones_the_running_stack_holds() {
    let fake = Fake::new();
    let workspace = workspace(&fake.root);
    configured(&workspace);
    fake.answer("docker-compose---file", HEALTHY);
    with_env(&[], || ports(&workspace).unwrap());
    let calls = fake.calls();
    assert!(calls
        .iter()
        .any(|call| call.contains("compose.dev.yml ps --all --format json")));
}

#[test]
fn up_starts_the_stack_and_waits_for_health() {
    let fake = Fake::new();
    let workspace = workspace(&fake.root);
    configured(&workspace);
    crate::test_support::init_repo(&fake.root);
    fs::write(fake.root.join("version"), "1\n").unwrap();
    crate::test_support::commit_all(&fake.root, "first");
    fake.answer("docker-compose---file", HEALTHY);
    with_env(
        &[("MISTY_DEV_LAN_IP", None), ("CLOUDFLARE_API_TOKEN", None)],
        || {
            up(&workspace, true, true).unwrap();
            up(&workspace, false, false).unwrap();
        },
    );
    assert!(
        fake.called("docker compose --file compose.dev.yml up --build --remove-orphans --detach")
    );
    assert!(fake.called("docker compose --file compose.dev.yml up --remove-orphans --detach"));
    assert!(fake.path(".misty/logs/startup.log").is_file());
    assert!(!environment::read(&workspace).unwrap()["LIVEKIT_API_SECRET"].is_empty());
    assert!(diagnostic_secrets(&workspace)
        .unwrap()
        .contains(&"fixture-token".to_string()));

    fake.fail("docker-compose", 1);
    with_env(&[("MISTY_DEV_LAN_IP", None)], || {
        assert!(up(&workspace, true, false).is_err())
    });
}

#[test]
fn development_secrets_are_made_once() {
    let fake = Fake::new();
    let workspace = workspace(&fake.root);
    assert!(validate_development_secrets(&workspace).is_err());
    initialize_development_secrets(&workspace).unwrap();
    let first = environment::read(&workspace).unwrap()["LIVEKIT_API_SECRET"].clone();
    initialize_development_secrets(&workspace).unwrap();
    assert_eq!(
        environment::read(&workspace).unwrap()["LIVEKIT_API_SECRET"],
        first
    );
    validate_development_secrets(&workspace).unwrap();
}

#[test]
fn down_and_logs_name_their_services() {
    let fake = Fake::new();
    let workspace = workspace(&fake.root);
    down(&workspace, true).unwrap();
    logs(&workspace, Some("api"), true, 50).unwrap();
    logs(&workspace, None, false, 10).unwrap();
    assert!(error(logs(&workspace, Some("--all"), false, 10)).contains("invalid"));
    assert!(fake.called("docker compose --file compose.dev.yml down --volumes --remove-orphans"));
    assert!(fake.called("docker compose --file compose.dev.yml logs --tail 50 --follow misty-api"));
    assert!(fake.called("docker compose --file compose.dev.yml logs --tail 10"));
}

#[test]
fn goose_runs_against_the_development_database() {
    let fake = Fake::new();
    let workspace = workspace(&fake.root);
    assert!(error(goose(&workspace, &[])).contains("goose command"));
    let arguments = ["status".to_string()];
    with_env(&[], || {
        assert!(error(goose(&workspace, &arguments)).contains("DB_MIGRATION_PASSWORD"))
    });
    configured(&workspace);
    let password = environment::read(&workspace).unwrap()["DB_MIGRATION_PASSWORD"].clone();
    with_env(&[("DB_HOST", Some("db.example"))], || {
        goose(&workspace, &arguments).unwrap()
    });
    assert!(fake.called(&format!(
        "goose -dir internal/platform/db/migrations postgres host=127.0.0.1 port=5435 user=misty password={password} dbname=misty_server sslmode=disable status"
    )));
    fake.fail("goose", 3);
    with_env(&[], || {
        let failure = goose(&workspace, &arguments).unwrap_err();
        assert!(failure.downcast_ref::<crate::hooks::Failed>().is_some());
    });
}

const TEST_DATABASE: [&str; 11] = [
    "TEST_DB_HOST",
    "TEST_DB_PORT",
    "TEST_DB_USER",
    "TEST_DB_PASSWORD",
    "TEST_DB_SSLMODE",
    "TEST_DB_NAME",
    "BOOTSTRAP_TEST_DB",
    "DB_PORT",
    "DB_USER",
    "DB_PASSWORD",
    "DB_NAME",
];

fn test_database_env<'a>(
    folder: &'a str,
    set: &[(&'a str, &'a str)],
) -> Vec<(&'a str, Option<&'a str>)> {
    let mut values: Vec<(&str, Option<&str>)> =
        TEST_DATABASE.iter().map(|name| (*name, None)).collect();
    values.push(("MISTY_ENV_DIR", Some(folder)));
    for (name, value) in set {
        values.retain(|(known, _)| known != name);
        values.push((name, Some(value)));
    }
    values
}

#[test]
fn tests_run_against_an_existing_database_without_bootstrapping() {
    let fake = Fake::new();
    let workspace = workspace(&fake.root);
    configured(&workspace);
    let folder = fake.path("no-env").display().to_string();
    let arguments = ["-run".to_string(), "TestX".to_string()];
    with_env(
        &test_database_env(&folder, &[("TEST_DB_HOST", "db.example")]),
        || {
            test(&workspace, &arguments).unwrap();
            assert_eq!(env::var("TEST_DB_NAME").unwrap(), "misty_server_test");
            assert_eq!(env::var("TEST_DB_PORT").unwrap(), "5435");
            assert_eq!(env::var("TEST_DB_USER").unwrap(), "misty");
        },
    );
    assert!(fake.called("go test -p 1 ./... -count=1 -run TestX"));
    assert!(!fake.called("docker"));
    fake.fail("go", 2);
    with_env(
        &test_database_env(
            &folder,
            &[
                ("TEST_DB_HOST", "db.example"),
                ("TEST_DB_NAME", "my_test_db"),
            ],
        ),
        || {
            let failure = test(&workspace, &[]).unwrap_err();
            assert!(failure.downcast_ref::<crate::hooks::Failed>().is_some());
            assert_eq!(env::var("TEST_DB_NAME").unwrap(), "my_test_db");
        },
    );
}

#[test]
fn migrations_keep_only_their_up_section() {
    assert_eq!(
        test_db::up_section("-- +goose Up\nA;\n-- +goose StatementBegin\nB;\n-- +goose Down\nC;\n"),
        "A;\nB;\n"
    );
    assert_eq!(test_db::up_section("nothing\n"), "");
}

#[test]
fn the_stack_test_stops_when_its_fake_cloudflare_cannot_start() {
    let fake = Fake::new();
    with_env(
        &[
            (
                "MISTY_ENV_DIR",
                Some(test_support::server_env().to_str().unwrap()),
            ),
            ("MISTY_HOST_PORT", None),
            ("MISTY_STACK_TEST_PROJECT", Some("misty-unit")),
        ],
        || {
            let failure = error(stack_test(&fake.root));
            assert!(failure.contains("fake Cloudflare"), "{failure}");
        },
    );
    assert!(fake.called("go build -o"));
    assert!(fake.called("docker compose -p misty-unit -f"));
    assert!(fake
        .calls()
        .iter()
        .any(|call| call.ends_with("down --volumes --remove-orphans")));
    assert!(fake.called("docker image rm misty-unit-tools:local misty-unit-api:local"));
}

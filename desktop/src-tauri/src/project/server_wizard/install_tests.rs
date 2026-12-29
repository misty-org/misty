use super::*;

#[test]
fn checks_release_and_commit_versions() {
    assert_eq!(checked_version("").unwrap(), "");
    assert_eq!(checked_version("  ").unwrap(), "");
    assert_eq!(checked_version("v1.2.3").unwrap(), "v1.2.3");
    assert_eq!(checked_version(" v0.10.200 ").unwrap(), "v0.10.200");
    let commit = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(checked_version(commit).unwrap(), commit);

    for bad in [
        "trunk",
        "v1.2",
        "v1.2.3-rc.1",
        "v1.2.3;id",
        "1.2.3",
        "v1.2.1234567",
        "0123456789abcdef",
        "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    ] {
        assert!(checked_version(bad).is_err(), "{bad}");
    }
}

#[test]
fn explains_known_server_errors_and_step_failures() {
    let known_cases = [
        (
            "write /var/lib/docker: no space left on device",
            "free space",
        ),
        (
            "E: Could not get lock /var/lib/dpkg/lock-frontend",
            "updating itself",
        ),
        (
            "Bind for 0.0.0.0:7881 failed: port is already allocated",
            "7881",
        ),
        (
            "Error response from daemon: manifest unknown",
            "ready to download",
        ),
        (
            "toomanyrequests: You have reached your pull rate limit",
            "hour",
        ),
        (
            "existing dns records; keep none before setup",
            "already points",
        ),
        ("cloudflare refused request", "Cloudflare refused"),
        ("missing CLOUDFLARE_API_TOKEN in cloudflare.env", "complete"),
    ];
    for (line, expected) in known_cases {
        let problem = known(&[line.to_owned()]).expect(line);
        assert!(
            problem.what.contains(expected) || problem.fix.contains(expected),
            "{line}: {problem:?}"
        );
    }
    assert!(known(&["all good".to_owned()]).is_none());

    let step_cases = [
        ("missing", "isn\u{2019}t on root@shop"),
        ("tools", "git and curl"),
        ("docker", "Docker"),
        ("taken", CODE),
        ("fetch", "GitHub"),
        ("version", "version"),
        ("write", "settings"),
        ("token", "Cloudflare token"),
        ("pull", "programs"),
        ("start", "didn\u{2019}t start"),
        ("backup", "backup"),
        ("other", "stopped in the middle"),
    ];
    for (code, expected) in step_cases {
        let problem = explained(code, &["last detail line".to_owned()], "root@shop");
        assert!(
            problem.what.contains(expected),
            "{code}: {:?}",
            problem.what
        );
        assert!(!problem.fix.is_empty(), "{code}");
    }
}

#[test]
fn settings_generation_omits_optional_owner_email_and_oauth_and_keeps_secrets_in_stdin() {
    let token = "cf-token-super-secret-0123456789";
    let upload = settings::install("", "misty.example.com", None, token).unwrap();

    // Script carries no secret and never touches oauth.env during install.
    assert!(!upload.script.contains(token));
    assert!(!upload.script.contains("oauth.env"));
    assert!(upload.script.contains("cloudflare.env"));
    assert!(upload.script.contains("database.env"));

    // Stdin carries misty.conf (without MISTY_OWNER_EMAIL), cloudflare.env, and database.env.
    let input = String::from_utf8(upload.input).unwrap();
    let mut lines = input.lines();
    let conf = settings::read_conf(lines.next());
    let cf_env = settings::read_conf(lines.next());
    let db_env = settings::read_conf(lines.next());

    assert!(conf.contains("MISTY_URL = misty.example.com"));
    assert!(!conf.contains("MISTY_OWNER_EMAIL"));
    assert_eq!(cf_env, format!("CLOUDFLARE_API_TOKEN='{token}'\n"));
    assert!(db_env.contains("DB_NAME='misty'"));

    // When owner_email is given and token is empty, MISTY_OWNER_EMAIL is written and token line stays blank.
    let with_email =
        settings::install("", "misty.example.com", Some("ana@example.com"), "").unwrap();
    let input = String::from_utf8(with_email.input).unwrap();
    let mut lines = input.lines();
    let conf = settings::read_conf(lines.next());
    let cf_line = lines.next().unwrap();
    assert!(conf.contains("MISTY_OWNER_EMAIL = ana@example.com"));
    assert!(cf_line.is_empty());

    // Google OAuth settings target oauth.env via stdin only.
    let id = "12345-client.apps.googleusercontent.com";
    let secret = "GOCSPX-google-secret-value-42";
    let google = settings::google("", id, secret).unwrap();
    assert!(google.script.contains("oauth.env"));
    assert!(!google.script.contains(id));
    assert!(!google.script.contains(secret));
    let oauth_env = settings::read_conf(String::from_utf8(google.input).unwrap().lines().next());
    assert_eq!(
        oauth_env,
        format!("GOOGLE_CLIENT_ID='{id}'\nGOOGLE_CLIENT_SECRET='{secret}'\n")
    );
}

#[cfg(unix)]
mod over_ssh {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;
    use crate::project::server_wizard::cloudflare::tests::FakeWeb;
    use crate::project::server_wizard::remote::tests::FakeServer;

    fn ready_server() -> FakeServer {
        let server = FakeServer::new();
        server.program(
            "uname",
            "case \"$1\" in -s) echo Linux;; *) echo x86_64;; esac\n",
        );
        server.program("id", "echo 0\n");
        server.program("nproc", "echo 2\n");
        server.program("curl", "exit 0\n");
        server.program(
            "df",
            "printf 'Filesystem 1024-blocks Used Available Capacity Mounted\\n/dev/vda1 52428800 10485760 41943040 20%% /\\n'\n",
        );
        server.program(
            "git",
            "case \"$1\" in\n\
  clone) mkdir -p \"$4/.git\"; printf 'name: misty\\n' > \"$4/compose.yml\" ;;\n\
  fetch) ;;\n\
  tag) echo v1.2.3 ;;\n\
  checkout) ;;\n\
esac\n",
        );
        server.program(
            "docker",
            "case \"$1\" in\n\
  version) echo 28.1.1 ;;\n\
  info) echo ok ;;\n\
  compose)\n\
    case \"$2\" in\n\
      version) echo 2.35.1 ;;\n\
      *) echo \"docker compose $*\" ;;\n\
    esac ;;\n\
esac\n",
        );
        server
    }

    fn site(web: &FakeWeb) -> Site {
        Site {
            base: Some(web.url.clone()),
            tries: 2,
            pause: Duration::from_millis(1),
        }
    }

    #[tokio::test]
    async fn install_runs_all_steps_writes_settings_via_stdin_and_omits_optional_files() {
        let server = ready_server();
        let web = FakeWeb::new(&[("/health", 200, json!({ "ok": true }))]).await;
        let host = server.host().await;
        let token = "cf-token-install-secret-1234567890";

        let events: Mutex<Vec<Event>> = Mutex::new(Vec::new());
        let tell = |event| events.lock().unwrap().push(event);
        let done = Job::new(&host, "root@shop", Action::Install, &tell, site(&web))
            .install(Install {
                hostname: "misty.example.com",
                token,
                owner_email: None,
                version: None,
            })
            .await;

        assert!(done.ok, "{:?}", done.problems);
        assert_eq!(done.version, "v1.2.3");
        assert_eq!(done.url, "https://misty.example.com");

        // Optional MISTY_OWNER_EMAIL and oauth.env were omitted.
        let conf = server.read("home/.misty/misty.conf");
        assert!(conf.contains("MISTY_URL = misty.example.com"));
        assert!(!conf.contains("MISTY_OWNER_EMAIL"));
        assert!(!server
            .dir
            .path()
            .join("home/.misty/rel/1.0.0/.env/server/oauth.env")
            .exists());

        // Token was written via stdin and never passed on the SSH CLI.
        assert_eq!(
            server.read("home/.misty/rel/1.0.0/.env/server/cloudflare.env"),
            format!("CLOUDFLARE_API_TOKEN='{token}'\n")
        );
        assert!(!server.read("args").contains(token));

        // Image pins were written into ~/misty-server/.env.
        let env = server.read("home/misty-server/.env");
        assert!(env.contains("MISTY_API_IMAGE=ghcr.io/misty-org/misty-server-api:v1.2.3"));
        assert!(env.contains("MISTY_TOOLS_IMAGE=ghcr.io/misty-org/misty-server-tools:v1.2.3"));

        // Every install step finished successfully.
        let finished: Vec<Step> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.done && event.ok)
            .map(|event| event.step)
            .collect();
        assert_eq!(
            finished,
            vec![
                Step::Server,
                Step::Docker,
                Step::Code,
                Step::Settings,
                Step::Start,
                Step::Connect,
            ]
        );
    }

    #[tokio::test]
    async fn redacts_secrets_in_streamed_events_and_error_problems() {
        let server = ready_server();
        let web = FakeWeb::new(&[("/health", 200, json!({ "ok": true }))]).await;
        let token = "cf-secret-stream-token-9876543210";
        server.program(
            "docker",
            &format!(
                "case \"$1\" in\n\
  version) echo 28.1.1 ;;\n\
  info) echo ok ;;\n\
  compose)\n\
    case \"$2\" in\n\
      version) echo 2.35.1 ;;\n\
      up) echo \"boom {token} api_key=secret-key-abc Bearer secret-jwt\" >&2; exit 1 ;;\n\
      *) echo \"docker compose $*\" ;;\n\
    esac ;;\n\
esac\n"
            ),
        );
        let host = server.host().await;
        let events: Mutex<Vec<Event>> = Mutex::new(Vec::new());
        let tell = |event| events.lock().unwrap().push(event);
        let done = Job::new(&host, "root@shop", Action::Install, &tell, site(&web))
            .install(Install {
                hostname: "misty.example.com",
                token,
                owner_email: None,
                version: None,
            })
            .await;

        assert!(!done.ok);
        assert_eq!(done.problems.len(), 1);
        let saw_redacted_line = events.lock().unwrap().iter().any(|event| {
            event
                .line
                .as_deref()
                .is_some_and(|line| line.contains("[hidden]") && line.contains("***"))
        });
        assert!(saw_redacted_line);
        for event in events.lock().unwrap().iter() {
            if let Some(line) = &event.line {
                assert!(!line.contains(token), "event leaked token: {line}");
                assert!(
                    !line.contains("secret-key-abc"),
                    "event leaked api_key: {line}"
                );
                assert!(!line.contains("secret-jwt"), "event leaked bearer: {line}");
            }
        }
        for problem in &done.problems {
            assert!(!problem.what.contains(token));
            assert!(!problem.what.contains("secret-key-abc"));
            assert!(!problem.what.contains("secret-jwt"));
            assert!(!problem.fix.contains(token));
        }
    }

    #[tokio::test]
    async fn refuses_to_overwrite_a_server_installed_for_another_hostname() {
        let server = ready_server();
        server.write("home/misty-server/compose.yml", "name: misty\n");
        server.write(
            "home/.misty/misty.conf",
            "[metadata]\nMISTY_MANIFEST = v1\n\n[server]\nMISTY_URL = other.example.com\n",
        );
        let web = FakeWeb::new(&[("/health", 200, json!({ "ok": true }))]).await;
        let host = server.host().await;
        let events: Mutex<Vec<Event>> = Mutex::new(Vec::new());
        let tell = |event| events.lock().unwrap().push(event);
        let done = Job::new(&host, "root@shop", Action::Install, &tell, site(&web))
            .install(Install {
                hostname: "misty.example.com",
                token: "cf-token-12345678901234567890",
                owner_email: None,
                version: None,
            })
            .await;
        assert!(!done.ok);
        assert!(done.problems[0].what.contains("other.example.com"));
        assert!(server
            .read("home/.misty/misty.conf")
            .contains("other.example.com"));
    }

    #[tokio::test]
    async fn update_stops_if_backup_fails_and_google_writes_oauth_env_via_stdin() {
        let server = ready_server();
        server.write("home/misty-server/compose.yml", "name: misty\n");
        server.write("home/misty-server/.git/HEAD", "ref: refs/heads/main\n");
        server.write(
            "home/.misty/misty.conf",
            "[metadata]\nMISTY_MANIFEST = v1\n\n[server]\nMISTY_URL = misty.example.com\n",
        );
        server.program(
            "docker",
            "case \"$1\" in\n\
  version) echo 28.1.1 ;;\n\
  info) echo ok ;;\n\
  compose)\n\
    case \"$2\" in\n\
      version) echo 2.35.1 ;;\n\
      exec) echo 'backup failed' >&2; exit 1 ;;\n\
      *) echo \"docker compose $*\" ;;\n\
    esac ;;\n\
esac\n",
        );
        let web = FakeWeb::new(&[("/health", 200, json!({ "ok": true }))]).await;
        let host = server.host().await;

        let update_events: Mutex<Vec<Event>> = Mutex::new(Vec::new());
        let tell_update = |event| update_events.lock().unwrap().push(event);
        let updated = Job::new(&host, "root@shop", Action::Update, &tell_update, site(&web))
            .update("")
            .await;
        assert!(!updated.ok);
        assert!(updated.problems[0].what.contains("backup"));
        assert!(!update_events
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event.step, Step::Code | Step::Start)));

        let google_id = "123-abc.apps.googleusercontent.com";
        let google_secret = "GOCSPX-secret_value_1";
        let google_events: Mutex<Vec<Event>> = Mutex::new(Vec::new());
        let tell_google = |event| google_events.lock().unwrap().push(event);
        let configured = Job::new(&host, "root@shop", Action::Google, &tell_google, site(&web))
            .google(google_id, google_secret)
            .await;
        assert!(configured.ok, "{:?}", configured.problems);
        assert_eq!(
            server.read("home/.misty/rel/1.0.0/.env/server/oauth.env"),
            format!("GOOGLE_CLIENT_ID='{google_id}'\nGOOGLE_CLIENT_SECRET='{google_secret}'\n")
        );
        assert!(!server.read("args").contains(google_secret));
    }
}

use serde_json::json;

use super::*;

fn progress(address: &str, hostname: &str, step: WizardStep) -> Progress {
    Progress {
        address: address.into(),
        hostname: hostname.into(),
        owner_email: String::new(),
        step,
        done: vec![WizardStep::Start],
        version: String::new(),
        updated_at: 0,
    }
}

#[test]
fn saves_loads_and_forgets_progress_without_storing_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    assert!(read_saved(folder).is_empty());

    // Initial draft before an address is chosen.
    let first = save(folder, progress("", "", WizardStep::Start), 100).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].address, "");

    // First save with an address replaces the empty-address draft.
    let mut second = progress("root@203.0.113.5", "misty.example.com", WizardStep::Domain);
    second.done = vec![WizardStep::Start, WizardStep::Server];
    second.owner_email = "ana@example.com".into();
    second.version = "v1.2.3".into();
    let saved = save(folder, second, 200).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].address, "root@203.0.113.5");
    assert_eq!(saved[0].updated_at, 200);

    // Persisted JSON only contains safe checklist fields — never any secrets.
    let raw = std::fs::read_to_string(folder.join(SAVED)).unwrap();
    let parsed: Vec<Value> = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed.len(), 1);
    let keys: HashSet<&str> = parsed[0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        HashSet::from([
            "address",
            "hostname",
            "ownerEmail",
            "step",
            "done",
            "version",
            "updatedAt",
        ])
    );

    // Multiple servers stay ordered newest-first and deduplicate by address.
    let saved = save(
        folder,
        progress(
            "ubuntu@198.51.100.2",
            "two.example.com",
            WizardStep::Cloudflare,
        ),
        300,
    )
    .unwrap();
    assert_eq!(
        saved.iter().map(|p| p.address.as_str()).collect::<Vec<_>>(),
        vec!["ubuntu@198.51.100.2", "root@203.0.113.5"]
    );
    let saved = save(
        folder,
        progress("root@203.0.113.5", "misty.example.com", WizardStep::Install),
        400,
    )
    .unwrap();
    assert_eq!(
        saved.iter().map(|p| p.address.as_str()).collect::<Vec<_>>(),
        vec!["root@203.0.113.5", "ubuntu@198.51.100.2"]
    );
    assert_eq!(saved[0].step, WizardStep::Install);

    // Forgetting one address removes only that entry.
    let mut remaining = read_saved(folder);
    remaining.retain(|kept| kept.address != "root@203.0.113.5");
    write_saved(folder, &remaining).unwrap();
    let reloaded = read_saved(folder);
    assert_eq!(reloaded.len(), 1);
    assert_eq!(reloaded[0].address, "ubuntu@198.51.100.2");

    // List is capped at MOST_SAVED entries.
    for i in 0..(MOST_SAVED + 5) {
        save(
            folder,
            progress(
                &format!("root@192.0.2.{i}"),
                "misty.example.com",
                WizardStep::Server,
            ),
            1_000 + i as i64,
        )
        .unwrap();
    }
    let capped = read_saved(folder);
    assert_eq!(capped.len(), MOST_SAVED);
    assert_eq!(
        capped[0].address,
        format!("root@192.0.2.{}", MOST_SAVED + 4)
    );

    // Rejects control characters and overly long fields.
    assert!(save(
        folder,
        progress("root@host\nid", "", WizardStep::Server),
        2_000
    )
    .is_err());
    assert!(save(
        folder,
        progress("root@host", &"a".repeat(LONGEST + 1), WizardStep::Domain),
        2_000
    )
    .is_err());
}

#[test]
fn validates_owner_email_safely() {
    for valid in ["ana@example.com", "team+ops@sub.example.org", "a@b.co"] {
        assert!(is_email(valid), "{valid}");
    }
    let too_long = format!("{}@example.com", "a".repeat(250));
    for invalid in [
        "",
        "ana",
        "@example.com",
        "ana@localhost",
        "a@b@c.com",
        "ana@example.com;id",
        "ana@example.com'x",
        "ana@example.com\"x",
        "ana@example.com#comment",
        "ana@example.com\\x",
        "ana @example.com",
        "ana@example.com\nid",
        &too_long,
    ] {
        assert!(!is_email(invalid), "{invalid}");
    }
}

#[test]
fn only_one_job_runs_per_server_at_a_time() {
    let server_a = "root@test-busy-a.example";
    let server_b = "root@test-busy-b.example";
    let first = Busy::on(server_a).unwrap();
    assert!(Busy::on(server_a).is_err());
    let other = Busy::on(server_b).unwrap();
    drop(first);
    assert!(Busy::on(server_a).is_ok());
    drop(other);
}

#[test]
fn recovery_file_is_written_with_private_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("misty-recovery.txt");
    write_private(&path, "MISTY_SERVER_SECRET=super-secret\n").unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "MISTY_SERVER_SECRET=super-secret\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn owner_code_parser_matches_only_valid_grouped_codes() {
    let output = "\
misty-setup:address=misty.example.com
Your one-time owner code (expires in 30 minutes):
  ABCD-EFGH-JKLM-NPQR
";
    assert_eq!(access::code_in(output), Some("ABCD-EFGH-JKLM-NPQR"));

    let long_output = "Code: ABCD-EFGH-JKLM-NPQR-STUV-WXYZ-2345-6789\n";
    assert_eq!(
        access::code_in(long_output),
        Some("ABCD-EFGH-JKLM-NPQR-STUV-WXYZ-2345-6789")
    );

    for invalid in [
        "",
        "ABCD-EFGH-JKLM",
        "AB-CD-EF-GH",
        "ABCD-EF$H-JKLM-NPQR",
        "2026-12-26",
        "one-time-owner-code",
        "misty-setup:address=misty.example.com",
    ] {
        assert_eq!(access::code_in(invalid), None, "{invalid}");
    }
}

#[test]
fn host_key_parser_accepts_known_formats_and_rejects_garbage() {
    let ed25519 = "AAAAC3NzaC1lZDI1NTE5AAAAIJb1sQvYkF4x4dQb3m0m9yqH3m3m9m2m1m0mNmMmLmKm";
    let parsed = remote::host_key(&format!("[203.0.113.5]:2222 ssh-ed25519 {ed25519}")).unwrap();
    assert_eq!(parsed.kind, "ED25519");
    assert!(parsed.fingerprint.starts_with("SHA256:"));
    assert!(!parsed.fingerprint.ends_with('='));

    let ecdsa = remote::host_key(&format!("203.0.113.5 ecdsa-sha2-nistp256 {ed25519}")).unwrap();
    assert_eq!(ecdsa.kind, "ECDSA");

    let rsa = remote::host_key(&format!("203.0.113.5 ssh-rsa {ed25519}")).unwrap();
    assert_eq!(rsa.kind, "RSA");

    for bad in [
        "",
        "# 203.0.113.5:22 SSH-2.0-OpenSSH_9.6",
        "203.0.113.5 ssh-ed25519",
        "203.0.113.5 ssh-ed25519 not!base64",
        "203.0.113.5 ssh-dss AAAA",
        &format!("203.0.113.5 ssh-ed25519 {ed25519} extra"),
    ] {
        assert!(remote::host_key(bad).is_none(), "{bad}");
    }
}

#[tokio::test]
async fn check_rejects_unknown_steps_and_invalid_inputs_without_leaking_secrets() {
    assert!(check("unknown", &json!({})).await.is_err());

    let bad_domain = check(
        "domain",
        &json!({ "hostname": "https://misty.example.com/path" }),
    )
    .await
    .unwrap();
    assert!(!bad_domain.ok);
    assert_eq!(bad_domain.problems.len(), 1);

    let bad_secret = "cf_bad token_with_spaces_12345";
    let bad_cf = check(
        "cloudflare",
        &json!({ "hostname": "misty.example.com", "token": bad_secret }),
    )
    .await
    .unwrap();
    assert!(!bad_cf.ok);
    for problem in &bad_cf.problems {
        assert!(!problem.what.contains(bad_secret));
        assert!(!problem.fix.contains(bad_secret));
    }

    let bad_server = check("server", &json!({ "address": "-oProxyCommand=id" }))
        .await
        .unwrap();
    assert!(!bad_server.ok);
    assert_eq!(bad_server.problems.len(), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn ssh_args_enforce_batch_mode_strict_host_keys_and_no_shell_injection() {
    let server = remote::tests::FakeServer::new();
    let host = server.host().await;

    let args = host.args("echo 'hello'; rm -rf /");
    assert!(args.iter().any(|arg| arg == "BatchMode=yes"));
    assert!(args.iter().any(|arg| arg == "StrictHostKeyChecking=yes"));
    assert!(args.iter().any(|arg| arg == "NumberOfPasswordPrompts=0"));
    assert!(args.iter().any(|arg| arg == "ControlMaster=no"));
    assert!(args
        .iter()
        .any(|arg| arg.starts_with("UserKnownHostsFile=")
            && arg.contains("server_wizard_known_hosts")));
    assert!(!args.iter().any(|arg| arg.contains("ForwardAgent=yes")));
    // Remote command is single-quoted for `sh -c` so embedded quotes cannot break out.
    let remote_cmd = args.last().unwrap();
    assert!(remote_cmd.starts_with("sh -c '"));
    assert!(remote_cmd.contains("echo '\\''hello'\\''; rm -rf /"));

    // Dangerous target addresses are rejected before invoking ssh.
    let ssh = server.dir.path().join("ssh");
    let keyscan = server.dir.path().join("ssh-keyscan");
    let misty = server.dir.path().join("misty");
    for bad in [
        "",
        "-oProxyCommand=id",
        "root@host;id",
        "root@host\nid",
        "root@a b",
    ] {
        assert!(
            Host::with(ssh.clone(), keyscan.clone(), bad, &misty)
                .await
                .is_err(),
            "{bad}"
        );
    }
}

#[cfg(unix)]
#[tokio::test]
async fn trusts_only_exact_confirmed_host_key_and_redacts_secrets_from_jobs() {
    use std::time::Duration;

    let server = remote::tests::FakeServer::new();
    let key = "AAAAC3NzaC1lZDI1NTE5AAAAIJb1sQvYkF4x4dQb3m0m9yqH3m3m9m2m1m0mNmMmLmKm";
    let key_line = format!("[203.0.113.5]:2222 ssh-ed25519 {key}");
    server.write("keys", &format!("{key_line}\n"));
    let host = server.host().await;

    let keys = host.keys().await;
    assert_eq!(keys.len(), 1);
    assert!(host.trust("SHA256:wrong-fingerprint").await.is_err());
    host.trust(&keys[0].fingerprint).await.unwrap();
    assert_eq!(
        server.read("misty/server_wizard_known_hosts"),
        format!("{key_line}\n")
    );

    // Fake an installed server whose docker prints secrets before failing.
    let cf_token = "cf-token-secret-do-not-leak-987654321";
    let google_secret = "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3";
    server.write("home/misty-server/compose.yml", "name: misty\n");
    server.write("home/misty-server/.git/HEAD", "ref: refs/heads/main\n");
    server.write(
        "home/.misty/misty.conf",
        "[metadata]\nMISTY_MANIFEST = v1\n\n[server]\nMISTY_URL = misty.example.com\n",
    );
    server.program(
        "uname",
        "case \"$1\" in -s) echo Linux;; *) echo x86_64;; esac\n",
    );
    server.program("id", "echo 0\n");
    server.program("curl", "exit 0\n");
    server.program(
        "df",
        "printf 'Filesystem 1024-blocks Used Available Capacity Mounted\\n/dev/vda1 52428800 10485760 41943040 20%% /\\n'\n",
    );
    server.program(
        "git",
        "case \"$1\" in clone) mkdir -p \"$4/.git\";; tag) echo v1.2.3;; esac\n",
    );
    server.program(
        "docker",
        &format!(
            "case \"$1\" in\n\
  version) echo 28.1.1 ;;\n\
  info) echo ok ;;\n\
  compose)\n\
    case \"$2\" in\n\
      version) echo 2.35.1 ;;\n\
      pull) echo \"leaked {cf_token} and {google_secret} and Bearer jwt-xyz\" >&2; exit 1 ;;\n\
    esac ;;\n\
esac\n"
        ),
    );

    let site = Site {
        base: Some("http://127.0.0.1:1".into()),
        tries: 1,
        pause: Duration::from_millis(1),
    };

    let install_events: Mutex<Vec<install::Event>> = Mutex::new(Vec::new());
    let tell_install = |event| install_events.lock().unwrap().push(event);
    let done = Job::new(
        &host,
        "root@shop",
        Action::Install,
        &tell_install,
        site.clone(),
    )
    .install(Install {
        hostname: "misty.example.com",
        token: cf_token,
        owner_email: None,
        version: None,
    })
    .await;
    assert!(!done.ok);
    assert!(install_events.lock().unwrap().iter().any(|event| event
        .line
        .as_deref()
        .is_some_and(|line| line.contains("[hidden]"))));
    for event in install_events.lock().unwrap().iter() {
        if let Some(line) = &event.line {
            assert!(!line.contains(cf_token), "event leaked token: {line}");
            assert!(!line.contains("jwt-xyz"), "event leaked bearer: {line}");
        }
    }
    for problem in &done.problems {
        assert!(
            !problem.what.contains(cf_token),
            "problem leaked token: {}",
            problem.what
        );
        assert!(!problem.fix.contains(cf_token));
        assert!(!problem.what.contains("jwt-xyz"));
    }

    let google_events: Mutex<Vec<install::Event>> = Mutex::new(Vec::new());
    let tell_google = |event| google_events.lock().unwrap().push(event);
    let done = Job::new(&host, "root@shop", Action::Google, &tell_google, site)
        .google("12345-app.apps.googleusercontent.com", google_secret)
        .await;
    assert!(!done.ok);
    assert!(google_events.lock().unwrap().iter().any(|event| event
        .line
        .as_deref()
        .is_some_and(|line| line.contains("[hidden]"))));
    for event in google_events.lock().unwrap().iter() {
        if let Some(line) = &event.line {
            assert!(
                !line.contains(google_secret),
                "event leaked google secret: {line}"
            );
            assert!(!line.contains("jwt-xyz"), "event leaked bearer: {line}");
        }
    }
    for problem in &done.problems {
        assert!(
            !problem.what.contains(google_secret),
            "problem leaked google secret: {}",
            problem.what
        );
        assert!(!problem.fix.contains(google_secret));
    }

    // Neither secret ever appeared on the SSH command line.
    let ssh_args = server.read("args");
    assert!(!ssh_args.contains(cf_token));
    assert!(!ssh_args.contains(google_secret));
}

use super::*;

fn good() -> ServerFacts {
    ServerFacts {
        os: "Ubuntu 24.04.1 LTS".into(),
        arch: "x86_64".into(),
        cpus: 2,
        memory_mb: 1_950,
        disk_free_gb: 34,
        admin: true,
        linux: true,
        ..ServerFacts::default()
    }
}

fn ran(said: &str) -> Ran {
    Ran {
        ok: true,
        said: said.into(),
        errors: String::new(),
    }
}

#[test]
fn a_fresh_server_from_a_provider_is_fine() {
    assert!(server_problems(&good()).is_empty());
    let with_docker = ServerFacts {
        docker: Some("28.1.1".into()),
        compose: Some("v2.35.1".into()),
        ..good()
    };
    assert!(server_problems(&with_docker).is_empty());
    let in_use = ServerFacts {
        installed: true,
        docker: Some("28.1.1".into()),
        admin: false,
        disk_free_gb: 6,
        ..good()
    };
    assert!(server_problems(&in_use).is_empty());
}

#[test]
fn every_problem_says_what_is_wrong_and_how_to_fix_it() {
    let docker = Some("20.10.0".to_owned());
    let cases = [
        (
            ServerFacts {
                linux: false,
                os: "Darwin".into(),
                ..good()
            },
            "Linux",
        ),
        (
            ServerFacts {
                arch: "riscv64".into(),
                ..good()
            },
            "processor",
        ),
        (
            ServerFacts {
                admin: false,
                ..good()
            },
            "install programs",
        ),
        (
            ServerFacts {
                memory_mb: 960,
                ..good()
            },
            "memory",
        ),
        (
            ServerFacts {
                disk_free_gb: 3,
                ..good()
            },
            "free space",
        ),
        (
            ServerFacts {
                docker: docker.clone(),
                compose: Some("2.21.0".into()),
                ..good()
            },
            "too old",
        ),
        (ServerFacts { docker, ..good() }, "Compose"),
    ];
    for (facts, words) in cases {
        let problems = server_problems(&facts);
        assert_eq!(problems.len(), 1, "{words}");
        assert!(problems[0].what.contains(words), "{}", problems[0].what);
        assert!(problems[0].fix.ends_with('.'));
    }
}

#[test]
fn compares_compose_versions_as_numbers() {
    let cases = [
        ("2.9.0", true),
        ("v2.25.9", true),
        ("2.26.0", false),
        ("2.100.1-desktop.1", false),
        ("5.0.0", false),
        ("unknown", false),
    ];
    for (version, older) in cases {
        assert_eq!(is_older(version, LEAST_COMPOSE), older, "{version}");
    }
}

#[test]
fn reads_what_the_server_says_among_its_own_words() {
    let said = "Welcome!\nmisty-setup:os=Linux\nmisty-setup:arch=aarch64\nmisty-setup:name=Debian GNU/Linux 13\n\
misty-setup:cpus=4\nmisty-setup:memory=4030000\nmisty-setup:disk=41943040\nmisty-setup:admin=yes\nmisty-setup:docker=\n\
misty-setup:installed=yes\nmisty-setup:address=Team.example.com\n";
    let facts = facts(&ran(said));
    assert_eq!(
        (
            facts.os.as_str(),
            facts.cpus,
            facts.memory_mb,
            facts.disk_free_gb
        ),
        ("Debian GNU/Linux 13", 4, 3_935, 40)
    );
    assert!(facts.admin && facts.installed && facts.docker.is_none());
    assert_eq!(facts.hostname, "team.example.com");
    assert!(server_problems(&facts).is_empty());
}

#[test]
fn the_screen_always_gets_the_address_even_when_there_is_none() {
    let server = serde_json::to_value(ServerFacts::default()).unwrap();
    let health = serde_json::to_value(HealthFacts::default()).unwrap();
    assert_eq!(
        (&server["hostname"], &server["installed"]),
        (&"".into(), &false.into())
    );
    assert_eq!(health["hostname"], "");
    assert!(server["hostKey"].is_null() && server.get("linux").is_none());
}

#[test]
fn tells_a_finished_one_time_step_from_a_part_that_stopped() {
    let lines = "misty-setup:ps={\"Service\":\"setup\",\"State\":\"exited\",\"ExitCode\":0,\"Health\":\"\"}\n\
misty-setup:ps={\"Service\":\"settings\",\"State\":\"exited\",\"ExitCode\":1}\n\
misty-setup:ps=[{\"Service\":\"api\",\"State\":\"running\",\"Health\":\"healthy\"},{\"Service\":\"livekit\",\"State\":\"exited\",\"ExitCode\":0}]\n\
misty-setup:ps={\"Service\":\"cloudflared\",\"State\":\"running\",\"Health\":\"unhealthy\"}\nmisty-setup:ps=not json\n";
    let services = services(lines);
    let of = |id: &str| {
        let service = services.iter().find(|service| service.id == id).unwrap();
        (service.ok, service.detail.as_str())
    };
    assert_eq!(of("setup"), (true, "Done"));
    assert_eq!(of("settings"), (false, "Stopped with code 1"));
    assert_eq!(of("api"), (true, "Running"));
    assert_eq!(of("livekit"), (false, "Stopped with code 0"));
    assert_eq!(of("cloudflared"), (false, "Running, but not answering"));
    assert_eq!(of("postgres"), (false, "Not started"));
}

#[test]
fn says_which_parts_are_down() {
    let mut facts = HealthFacts {
        disk_free_gb: 20,
        services: services(""),
        ..HealthFacts::default()
    };
    assert!(health_problems(&facts)[0]
        .what
        .contains("isn\u{2019}t running"));
    for service in &mut facts.services {
        service.ok = service.id != "livekit";
    }
    assert_eq!(health_problems(&facts)[0].what, "Not working: Calls.");
    for service in &mut facts.services {
        service.ok = true;
    }
    assert!(health_problems(&facts).is_empty());
    facts.disk_free_gb = 1;
    assert_eq!(health_problems(&facts).len(), 1);
}

#[cfg(unix)]
mod over_ssh {
    use super::*;
    use crate::project::server_wizard::remote::tests::FakeServer;

    async fn look(server: &FakeServer) -> Looked {
        super::super::server(&server.host().await, "root@shop").await
    }

    #[tokio::test]
    async fn looks_at_a_server_without_changing_it() {
        let server = FakeServer::new();
        server.program(
            "uname",
            "case \"$1\" in -s) echo Linux;; *) echo x86_64;; esac\n",
        );
        server.program("sudo", "exit 1\n");
        server.program("id", "echo 1000\n");
        server.program("docker", "exit 1\n");
        let looked = look(&server).await;
        assert_eq!(looked.facts.arch, "x86_64");
        assert!(!looked.facts.installed && !looked.facts.admin && looked.facts.docker.is_none());
        assert!(looked
            .problems
            .iter()
            .any(|problem| problem.what.contains("install programs")));
        let home = std::fs::read_dir(server.dir.path().join("home")).unwrap();
        assert_eq!(home.count(), 0);
    }

    #[tokio::test]
    async fn an_unknown_server_shows_its_key_first() {
        let server = FakeServer::new();
        server.write(
            "refuse",
            "No ED25519 host key is known for shop\nHost key verification failed.\n",
        );
        server.write(
            "keys",
            "shop ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJb1sQvYkF4x4dQb3m0m9yqH3m3m9m2m1m0mNmMmLmKm\n",
        );
        let looked = look(&server).await;
        assert_eq!(looked.facts.host_key.unwrap().kind, "ED25519");
        assert_eq!(looked.problems.len(), 1);
        server.write(
            "refuse",
            "WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!\n",
        );
        assert!(look(&server).await.facts.host_key.is_none());
    }

    #[tokio::test]
    async fn health_says_which_server_it_is_and_whether_there_is_an_update() {
        let server = FakeServer::new();
        let host = server.host().await;
        let missing = health(&host, "root@shop").await.unwrap_err();
        assert!(missing.what.contains("isn\u{2019}t on"));
        server.write("home/misty-server/compose.yml", "name: misty\n");
        server.write(
            "home/.misty/misty.conf",
            "[metadata]\nMISTY_MANIFEST = v1\n\n[server]\nMISTY_URL = 'Misty.example.com'\n",
        );
        server.program("id", "echo 0\n");
        server.program(
            "git",
            "case \"$1\" in describe) echo v1.2.0;; tag) printf 'v1.3.0-rc.1\\nv1.3.0\\nv1.2.0\\n';; esac\n",
        );
        server.program(
            "docker",
            "echo '{\"Service\":\"api\",\"State\":\"running\",\"Health\":\"healthy\"}'\n",
        );
        let facts = health(&host, "root@shop").await.unwrap();
        assert_eq!(facts.hostname, "misty.example.com");
        assert_eq!(
            (
                facts.version.as_str(),
                facts.latest.as_str(),
                facts.update_available
            ),
            ("v1.2.0", "v1.3.0", true)
        );
        assert!(facts
            .services
            .iter()
            .any(|service| service.id == "api" && service.ok));
    }
}

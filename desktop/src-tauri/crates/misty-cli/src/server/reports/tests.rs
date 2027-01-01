use std::{fs, path::Path};

use serde_json::{json, Value};

use super::*;
use crate::{environment, process::CommandSpec, test_support::Fake};

const TOKEN: &str = "misty_op_fixture";

fn workspace(fake: &Fake) -> Workspace {
    Workspace {
        root: fake.root.clone(),
        misty: fake.root.clone(),
        server: fake.root.clone(),
        website: fake.root.clone(),
        features: fake.root.join("src/features"),
        cli: fake.root.join("cli"),
        cloud: fake.root.clone(),
    }
}

fn development(fake: &Fake) -> Server {
    let workspace = workspace(fake);
    environment::configure_for_tests(&workspace);
    environment::set(&workspace, "MISTY_OPERATOR_TOKEN", TOKEN).unwrap();
    fake.keep_input("curl");
    Server::open(&workspace, None).unwrap()
}

fn deployed(fake: &Fake) -> Server {
    fake.keep_input("ssh");
    Server::open(&workspace(fake), Some("misty-vps")).unwrap()
}

fn reply(status: u16, body: Value) -> String {
    format!("HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\n\r\n{body}")
}

fn error<T>(result: Result<T>) -> String {
    match result {
        Ok(_) => panic!("expected an error"),
        Err(error) => format!("{error:#}"),
    }
}

fn sample() -> Value {
    json!({
        "seq": 42, "id": "report_1", "space_id": "space_1", "space_name": "Studio",
        "private": true, "status": "open", "reason": "self_harm", "note": "",
        "reported": {"user_id": "user_ben", "username": "ben"},
        "reporter": {"user_id": "user_cat", "username": "cat"},
        "created_at": "2026-12-22T12:00:00Z", "files": []
    })
}

#[test]
fn listing_sends_the_token_on_curls_input_alone() {
    let fake = Fake::new();
    let server = development(&fake);
    fake.answer("curl", &reply(200, json!({"reports": [sample()]})));
    let shown = list(&server, &List::default()).unwrap();
    assert!(
        shown.starts_with("report_1\n  open, reported 2026-12-2"),
        "{shown}"
    );
    assert!(shown.contains("(number 42)\n  Reason    self harm\n  Space     Studio (space_1)\n"));
    assert!(
        shown.contains("  Settle    misty dev server reports settle report_1 actioned|dismissed\n")
    );
    assert!(shown.ends_with("\nNo older open reports.\n"), "{shown}");
    assert_eq!(
        fake.calls(),
        ["curl --disable --noproxy * --include --max-time 30 --silent --show-error --config -"]
    );
    assert_eq!(
        fake.input("curl"),
        format!(
            "url = \"http://127.0.0.1:8081/operator/v1/reports?status=open&limit=20\"\nheader = \"Authorization: Bearer {TOKEN}\"\nrequest = \"GET\"\n"
        )
    );
}

#[test]
fn a_full_page_names_the_command_for_the_next_one() {
    let fake = Fake::new();
    let server = deployed(&fake);
    let mut older = sample();
    older["seq"] = json!(7);
    fake.answer("ssh", &reply(200, json!({"reports": [sample(), older]})));
    let options = List {
        status: Some(Status::All),
        space: Some("space_1".into()),
        before: Some(50),
        limit: Some(2),
    };
    let shown = list(&server, &options).unwrap();
    assert!(
        shown.ends_with("\nOlder ones: misty dev server reports --ssh misty-vps --status all --space space_1 --limit 2 --before 7\n"),
        "{shown}"
    );
    assert!(fake
        .input("ssh")
        .contains("/reports?status=all&limit=2&space_id=space_1&before=50\"\n"));

    fake.answer("ssh", &reply(200, json!({"reports": []})));
    assert_eq!(list(&server, &options).unwrap(), "No older reports.\n");
    let odd = List {
        space: Some("space_1&status=all".into()),
        ..List::default()
    };
    assert!(error(list(&server, &odd)).contains("isn't an ID"));
    let settled = List {
        status: Some(Status::Settled),
        ..List::default()
    };
    assert_eq!(list(&server, &settled).unwrap(), "No settled reports.\n");
}

#[test]
fn reported_text_cannot_act_on_the_terminal_or_pass_for_the_commands_own() {
    let mut report = sample();
    report["private"] = json!(false);
    report["space_name"] = json!("Stu\u{1b}[2Jdio\nreport_9");
    report["reported"]["username"] = json!("b\u{202e}en\u{7}");
    report["note"] = json!("\u{1b}]0;owned\u{7}odd\u{2028}more");
    report["reporter"] = Value::Null;
    report["message"] = json!({
        "content": [
            {"type": "text", "text": "\u{1b}[31mred\u{9b}0m\r\nreport_2\n  dismissed\thi "},
            {"type": "mention", "label": "ana", "user_id": "u"},
            {"type": "link", "label": " plan", "url": "/spaces/1"}
        ],
        "artifacts": [{"name": "Plan\u{1b}c.md", "mime": "text/markdown", "size": 2100}],
        "created_at": "2026-12-22T12:00:00Z", "edited_at": "2026-12-22T12:30:00Z"
    });
    report["files"] = json!([{"id": "attachment_1", "display_name": "a\u{1b}[8m.txt", "mime_type": "text/plain", "size_bytes": 1}]);
    let shown = show::report(&report, Some("misty-vps"));
    assert!(
        !shown
            .chars()
            .any(|character| (character.is_control() && character != '\n')
                || character == '\u{202e}'),
        "{shown:?}"
    );
    for expected in [
        "  Space     Stu[2Jdio report_9 (space_1)\n",
        "  Seen by   you and the Space's admins\n",
        "  Reported  ben (user_ben)\n",
        "  By        an account that has been deleted\n",
        "  Note\n    │ ]0;ownedodd\n    │ more\n",
        ", edited 2026-12-2",
        "    │ [31mred0m\n    │ report_2\n    │   dismissed hi @ana plan (/spaces/1)\n",
        "  Artifact  Planc.md (text/markdown, 2.1 KB)\n",
        "  File      a[8m.txt (text/plain, 1 byte)\n            misty dev server reports --ssh misty-vps download report_1 attachment_1\n",
    ] {
        assert!(shown.contains(expected), "{expected:?} in {shown}");
    }
}

#[test]
fn settled_reports_say_who_settled_them_and_offer_nothing_more() {
    let mut report = sample();
    report["status"] = json!("actioned");
    report["settled_at"] = json!("2026-12-22T12:00:00Z");
    report["settled_by"] = json!("operator");
    let shown = show::report(&report, None);
    assert!(shown.contains("  Seen by   you alone: it's from a direct or group chat\n"));
    assert!(shown.contains("  Settled   by you, 2026-12-2"));
    assert!(!shown.contains("misty dev server reports"));
    report["settled_by"] = json!("space");
    assert!(show::report(&report, None).contains("  Settled   by a Space admin, "));
}

#[test]
fn sizes_are_short() {
    for (bytes, shown) in [
        (0, "0 bytes"),
        (1, "1 byte"),
        (999, "999 bytes"),
        (1_500, "1.5 KB"),
        (2_000_000, "2.0 MB"),
        (3_000_000_000, "3.0 GB"),
    ] {
        assert_eq!(show::size(bytes), shown);
    }
}

#[test]
fn settling_sends_the_decision_and_explains_refusals() {
    let fake = Fake::new();
    let server = development(&fake);
    fake.answer(
        "curl",
        &reply(200, json!({"report": {"status": "actioned"}})),
    );
    let done = settle(&server, "report_1", Decision::Actioned).unwrap();
    assert!(
        done.starts_with("Settled report_1 as actioned. That records"),
        "{done}"
    );
    assert!(error(settle(&server, "report_1", Decision::Dismissed)).contains("didn't say"));
    let sent = fake.input("curl");
    assert!(sent.contains("/operator/v1/reports/report_1\"\n"), "{sent}");
    assert!(
        sent.ends_with("request = \"PATCH\"\nheader = \"Content-Type: application/json\"\ndata = \"{\\\"status\\\":\\\"dismissed\\\"}\"\n"),
        "{sent}"
    );
    fake.answer(
        "curl",
        &reply(200, json!({"report": {"status": "dismissed"}})),
    );
    assert_eq!(
        settle(&server, "report_1", Decision::Dismissed).unwrap(),
        "Settled report_1 as dismissed."
    );

    let calls = fake.calls().len();
    for bad in ["", "..", "a/b", "report_1?x", "-x y"] {
        assert!(
            error(settle(&server, bad, Decision::Dismissed)).contains("isn't an ID"),
            "{bad}"
        );
    }
    assert_eq!(fake.calls().len(), calls);

    for (answer, said) in [
        (
            reply(401, json!({"code": "operator_unauthorized"})),
            "misty dev server up",
        ),
        (reply(404, json!({"code": "not_found"})), "no such report"),
        (
            "HTTP/1.1 404 Not Found\r\n\r\n404 page not found\n".into(),
            "too old",
        ),
        (
            reply(409, json!({"code": "version_conflict"})),
            "already settled",
        ),
        (
            reply(503, json!({"code": "library_direct_transfer_unavailable"})),
            "no file storage",
        ),
        (
            reply(400, json!({"code": "odd\u{1b}[2J"})),
            "(HTTP 400, odd[2J)",
        ),
        ("HTTP/1.1 502 Bad\r\n\r\n<html>".into(), "(HTTP 502)"),
        ("HTTP/1.1 200 OK\r\n\r\n<html>".into(), "not JSON"),
    ] {
        fake.answer("curl", &answer);
        let failure = error(settle(&server, "report_1", Decision::Dismissed));
        assert!(failure.contains(said), "{said}: {failure}");
        assert!(!failure.contains(TOKEN));
    }
    fake.fail("curl", 7);
    assert!(error(list(&server, &List::default())).contains("start it with misty dev server up"));
}

#[test]
fn a_deployed_server_is_reached_over_ssh_without_its_token_coming_here() {
    let fake = Fake::new();
    let server = deployed(&fake);
    fake.answer("ssh", &reply(200, json!({"reports": []})));
    list(&server, &List::default()).unwrap();
    assert!(
        fake.called("ssh -T -a -x -o ConnectTimeout=15 -o LogLevel=ERROR -- misty-vps sh -c 'exec 3<&0 </dev/null")
    );
    assert_eq!(
        fake.input("ssh"),
        "url = \"http://127.0.0.1:8081/operator/v1/reports?status=open&limit=20\"\nrequest = \"GET\"\n"
    );
    fake.answer("ssh", &reply(401, json!({"code": "operator_unauthorized"})));
    assert!(error(list(&server, &List::default())).contains("misty-vps refused its operator token"));
    for (code, said) in [
        (255, "couldn't connect to misty-vps over SSH"),
        (90, "misty-vps has no operator token to read"),
        (91, "couldn't read the operator token on misty-vps"),
        (92, "empty or damaged"),
        (7, "didn't answer at http://127.0.0.1:8081"),
    ] {
        fake.fail("ssh", code);
        let failure = error(list(&server, &List::default()));
        assert!(failure.contains(said), "{code}: {failure}");
    }
    for host in ["", "-oProxyCommand=x", "a b", "a;b", "a\nb", "$(x)"] {
        assert!(
            error(Server::open(&workspace(&fake), Some(host))).contains("--ssh takes"),
            "{host}"
        );
    }
    for host in ["misty-vps", "root@203.0.113.7", "ssh://me@[::1]:22"] {
        assert!(
            Server::open(&workspace(&fake), Some(host)).is_ok(),
            "{host}"
        );
    }
}

/// Runs what SSH would have the server's login shell run, beside the fake docker and curl.
fn on_the_server(fake: &Fake) -> std::process::Output {
    CommandSpec::new("sh")
        .args(["-c", &api::remote_command()])
        .capture_with_input(&fake.root, b"url = \"http://127.0.0.1:8081/\"\n")
        .unwrap()
}

#[test]
fn the_server_side_reads_the_token_and_pipes_it_to_curl() {
    let fake = Fake::new();
    fake.keep_input("curl");
    fake.answer("docker-run", &format!("{TOKEN}\n"));
    fake.answer("curl", "HTTP/1.1 200 OK\r\n\r\n{}");
    let output = on_the_server(&fake);
    assert!(output.status.success());
    assert_eq!(output.stdout, b"HTTP/1.1 200 OK\r\n\r\n{}");
    assert_eq!(
        fake.input("curl"),
        format!("header = \"Authorization: Bearer {TOKEN}\"\nurl = \"http://127.0.0.1:8081/\"\n")
    );
    let calls = fake.calls();
    assert_eq!(calls[0], "docker volume inspect misty_operator_token");
    assert!(calls[1].starts_with(
        "docker run --rm --quiet --log-driver none --network none --volume misty_operator_token:/token:ro alpine:"
    ));
    assert!(calls[2].starts_with("curl --disable --noproxy * "));
    assert!(calls.iter().all(|call| !call.contains(TOKEN)));

    fake.fail("curl", 7);
    assert_eq!(on_the_server(&fake).status.code(), Some(7));
    for token in ["", "a\"b", "a b", "a\nurl = x"] {
        fake.answer("docker-run", token);
        assert_eq!(on_the_server(&fake).status.code(), Some(92), "{token:?}");
    }
    fake.fail("docker-run", 125);
    assert_eq!(on_the_server(&fake).status.code(), Some(91));
    fake.fail("docker-volume", 1);
    let before = fake.calls().len();
    assert_eq!(on_the_server(&fake).status.code(), Some(90));
    assert_eq!(fake.calls().len(), before + 1);
}

fn download(fake: &Fake, server: &Server, output: Option<&Path>) -> Result<(PathBuf, u64)> {
    fake.answer("curl---disable---fail", "an awful file\n");
    download::save(server, "report_1", "attachment_1", output)
}

#[test]
fn downloads_are_private_and_never_replace_a_file() {
    let fake = Fake::new();
    let server = development(&fake);
    let descriptor = |url: &str| reply(200, json!({"url": url, "filename": "../awful.txt"}));
    let signed = "https://r2.example/awful?X-Amz-Signature=signed";
    fake.answer("curl---disable---noproxy", &descriptor(signed));
    let folder = fake.path("saved");
    fs::create_dir(&folder).unwrap();
    let (path, size) = download(&fake, &server, Some(&folder)).unwrap();
    assert_eq!(path, folder.join("_awful.txt"));
    assert_eq!(size, 14);
    assert_eq!(fs::read(&path).unwrap(), b"an awful file\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(fake.input("curl"), format!("url = \"{signed}\"\n"));
    assert!(fake.called("curl --disable --fail --proto =https "));
    assert!(fake.calls().iter().all(|call| !call.contains("signed")));

    fs::write(&path, "mine").unwrap();
    assert!(error(download(&fake, &server, Some(&folder))).contains("already exists"));
    assert_eq!(fs::read(&path).unwrap(), b"mine");
    let named = folder.join("evidence.bin");
    assert_eq!(download(&fake, &server, Some(&named)).unwrap().0, named);
    let missing = folder.join("none/evidence.bin");
    assert!(error(download(&fake, &server, Some(&missing))).contains("could not write in"));

    let other = folder.join("other.bin");
    fake.fail("curl---disable---fail", 22);
    assert!(error(download(&fake, &server, Some(&other))).contains("could not download"));
    fake.answer(
        "curl---disable---noproxy",
        &descriptor("http://r2.example/x"),
    );
    assert!(error(download(&fake, &server, Some(&other))).contains("isn't https"));
    fake.answer("curl---disable---noproxy", &reply(200, json!({})));
    assert!(error(download(&fake, &server, Some(&other))).contains("no download address"));
    assert!(error(download::save(&server, "report_1", "../x", None)).contains("isn't an ID"));
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
}

#[test]
fn listing_options_do_not_reach_the_other_commands() {
    let fake = Fake::new();
    let options = Reports {
        ssh: Some("misty-vps".into()),
        list: List {
            limit: Some(5),
            ..List::default()
        },
        command: Some(ReportsCommand::Settle {
            report: "report_1".into(),
            decision: Decision::Dismissed,
        }),
    };
    assert!(error(run(&workspace(&fake), options)).contains("only list reports"));
    assert!(fake.calls().is_empty());
}

#[test]
fn every_command_runs_from_its_options() {
    let fake = Fake::new();
    fake.answer("ssh", &reply(200, json!({"reports": [sample()]})));
    let options = |command| Reports {
        ssh: Some("misty-vps".into()),
        list: List::default(),
        command,
    };
    run(&workspace(&fake), options(None)).unwrap();
    fake.answer(
        "ssh",
        &reply(200, json!({"report": {"status": "dismissed"}})),
    );
    let settle = ReportsCommand::Settle {
        report: "report_1".into(),
        decision: Decision::Dismissed,
    };
    run(&workspace(&fake), options(Some(settle))).unwrap();
    fake.answer(
        "ssh",
        &reply(200, json!({"url": "https://r2.example/x", "filename": "x"})),
    );
    let output = fake.path("x");
    let download = ReportsCommand::Download {
        report: "report_1".into(),
        file: "attachment_1".into(),
        output: Some(output.clone()),
    };
    run(&workspace(&fake), options(Some(download))).unwrap();
    assert!(output.is_file());

    let empty = Fake::new();
    let missing = Reports {
        ssh: None,
        ..options(None)
    };
    assert!(error(run(&workspace(&empty), missing)).contains("MISTY_OPERATOR_TOKEN is missing"));
}

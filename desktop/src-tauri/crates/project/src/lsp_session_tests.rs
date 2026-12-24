use super::*;

const URI: &str = "file:///work/a.py";

fn from(client: &str, mut message: Value) -> String {
    message["jsonrpc"] = json!("2.0");
    message[CLIENT] = json!(client);
    message.to_string()
}

fn sent(messages: &[String]) -> Vec<Value> {
    messages
        .iter()
        .map(|it| serde_json::from_str(it).unwrap())
        .collect()
}

fn methods(messages: &[String]) -> Vec<String> {
    sent(messages)
        .iter()
        .map(|it| it["method"].as_str().unwrap_or("answer").to_owned())
        .collect()
}

fn open(client: &str, text: &str) -> String {
    from(
        client,
        json!({ "method": "textDocument/didOpen", "params": { "textDocument": {
            "uri": URI, "languageId": "python", "version": 0, "text": text } } }),
    )
}

fn setup(client: &str) -> String {
    from(
        client,
        json!({ "id": 1, "method": "initialize", "params": { "capabilities": {} } }),
    )
}

/// Answers the setup request in `out`, the way a server would.
fn answer_setup(session: &mut Session, out: &Out) -> Out {
    let asked = sent(&out.server);
    let asked = asked
        .iter()
        .find(|it| it["method"] == "initialize")
        .expect("setup");
    session.from_server(
        &json!({ "jsonrpc": "2.0", "id": asked["id"], "result": { "capabilities": {
            "textDocumentSync": { "change": 2, "save": { "includeText": true } } } } })
        .to_string(),
    )
}

fn running() -> Session {
    let mut session = Session::new(Path::new("/work"));
    session.began();
    let out = session.from_client(&setup("w1|a"));
    answer_setup(&mut session, &out);
    session
}

#[test]
fn a_second_page_shares_the_first_setup_and_sees_the_problems_found() {
    let mut session = Session::new(Path::new("/my work"));
    session.began();
    let out = session.from_client(&setup("w1|a"));
    assert_eq!(
        sent(&out.server)[0]["params"]["rootUri"],
        "file:///my%20work"
    );
    let done = answer_setup(&mut session, &out);
    assert_eq!(methods(&done.server), ["initialized"]);
    let answer = &sent(&done.clients)[0];
    assert_eq!(
        (&answer["id"], &answer[CLIENT]),
        (&json!(1), &json!("w1|a"))
    );
    assert_eq!(
        answer["result"]["capabilities"]["textDocumentSync"]["change"],
        1
    );

    session.from_server(
        &json!({ "method": "textDocument/publishDiagnostics",
            "params": { "uri": URI, "diagnostics": [{ "message": "wrong" }] } })
        .to_string(),
    );
    let second = session.from_client(&setup("w2|b"));
    assert!(second.server.is_empty());
    let got = sent(&second.clients);
    assert_eq!(got[0][CLIENT], "w2|b");
    assert_eq!(got[1]["params"]["diagnostics"][0]["message"], "wrong");
}

#[test]
fn a_server_may_say_little_about_itself() {
    let short = json!({ "capabilities": { "textDocumentSync": 1 } });
    for result in [short, json!({ "capabilities": null }), Value::Null] {
        let mut session = Session::new(Path::new("/work"));
        session.began();
        session.from_client(&setup("w1|a"));
        let answer = json!({ "jsonrpc": "2.0", "id": 1, "result": result });
        let done = session.from_server(&answer.to_string());
        assert_eq!(methods(&done.server), ["initialized"]);
        let sync = &sent(&done.clients)[0]["result"]["capabilities"]["textDocumentSync"];
        assert_eq!(
            *sync,
            json!({ "openClose": true, "change": 1, "save": null })
        );
    }
}

#[test]
fn answers_go_to_the_page_that_asked() {
    let mut session = running();
    session.from_client(&setup("w2|b"));
    let hover = |client| from(client, json!({ "id": 7, "method": "textDocument/hover" }));
    let one = session.from_client(&hover("w1|a"));
    let two = session.from_client(&hover("w2|b"));
    let ids = [&sent(&one.server)[0]["id"], &sent(&two.server)[0]["id"]].map(Value::clone);
    assert_ne!(ids[0], ids[1]);
    assert!(sent(&one.server)[0][CLIENT].is_null());

    let answer = session.from_server(&json!({ "id": ids[1], "result": "two" }).to_string());
    let answer = &sent(&answer.clients)[0];
    assert_eq!(
        (&answer["id"], &answer[CLIENT]),
        (&json!(7), &json!("w2|b"))
    );

    let stop = session.from_client(&from(
        "w1|a",
        json!({ "method": "$/cancelRequest", "params": { "id": 7 } }),
    ));
    assert_eq!(sent(&stop.server)[0]["params"]["id"], ids[0]);
}

#[test]
fn a_file_opened_twice_is_opened_once_and_closed_by_the_last_page() {
    let mut session = running();
    session.from_client(&setup("w2|b"));
    assert_eq!(
        methods(&session.from_client(&open("w1|a", "x")).server),
        ["textDocument/didOpen"]
    );
    assert!(session.from_client(&open("w2|b", "x")).server.is_empty());
    let changed = session.from_client(&from(
        "w2|b",
        json!({ "method": "textDocument/didChange", "params": {
            "textDocument": { "uri": URI, "version": 0 }, "contentChanges": [{ "text": "y" }] } }),
    ));
    assert_eq!(
        sent(&changed.server)[0]["params"]["textDocument"]["version"],
        2
    );
    let close = |client| {
        from(
            client,
            json!({ "method": "textDocument/didClose",
                "params": { "textDocument": { "uri": URI } } }),
        )
    };
    assert!(session.from_client(&close("w1|a")).server.is_empty());
    assert_eq!(
        methods(&session.from_client(&close("w2|b")).server),
        ["textDocument/didClose"]
    );
}

#[test]
fn a_reloaded_page_takes_over_from_the_one_before() {
    let mut session = running();
    session.from_client(&open("w1|a", "x"));
    let out = session.from_client(&setup("w1|later"));
    assert_eq!(methods(&out.server), ["textDocument/didClose"]);
    assert_eq!(methods(&out.clients), ["answer"]);
    assert_eq!(
        methods(&session.from_client(&open("w1|later", "x")).server),
        ["textDocument/didOpen"]
    );
}

#[test]
fn a_restarted_server_is_set_up_with_the_files_that_were_open() {
    let mut session = running();
    session.from_client(&open("w1|a", "x"));
    session.from_client(&from(
        "w1|a",
        json!({ "id": 3, "method": "textDocument/hover" }),
    ));
    let ended = session.ended();
    assert_eq!(sent(&ended.clients)[0]["id"], 3);
    assert!(!sent(&ended.clients)[0]["error"].is_null());

    // Typing and asking while it is down is not lost.
    session.from_client(&from(
        "w1|a",
        json!({ "method": "textDocument/didChange", "params": {
            "textDocument": { "uri": URI }, "contentChanges": [{ "text": "xy" }] } }),
    ));
    let held = session.from_client(&from(
        "w1|a",
        json!({ "id": 4, "method": "textDocument/hover" }),
    ));
    assert!(held.server.is_empty() && held.clients.is_empty());

    let again = session.began();
    assert_eq!(methods(&again.server), ["initialize"]);
    let ready = answer_setup(&mut session, &again);
    assert_eq!(
        methods(&ready.server),
        ["initialized", "textDocument/didOpen", "textDocument/hover"]
    );
    assert_eq!(
        sent(&ready.server)[1]["params"]["textDocument"]["text"],
        "xy"
    );
    assert!(ready.clients.is_empty());
}

#[test]
fn what_a_server_asks_is_answered_without_a_page() {
    let mut session = running();
    let ask = |session: &mut Session, method: &str| {
        let out = session.from_server(
            &json!({ "id": "s1", "method": method, "params": { "items": [{}, {}] } }).to_string(),
        );
        assert!(out.clients.is_empty());
        sent(&out.server)[0].clone()
    };
    assert_eq!(
        ask(&mut session, "workspace/configuration")["result"],
        json!([null, null])
    );
    assert_eq!(ask(&mut session, "client/registerCapability")["id"], "s1");
    assert_eq!(ask(&mut session, "made/up")["error"]["code"], NOT_FOUND);
}

#[test]
fn saving_and_changes_on_disk_are_passed_on() {
    let mut session = running();
    let save = from(
        "w1|a",
        json!({ "method": "textDocument/didSave", "params": { "textDocument": { "uri": URI } } }),
    );
    assert!(session.from_client(&save).server.is_empty());
    session.from_client(&open("w1|a", "x"));
    assert_eq!(
        sent(&session.from_client(&save).server)[0]["params"]["text"],
        "x"
    );
    let out = session.files_changed(&[(URI.into(), 3)]);
    assert_eq!(sent(&out.server)[0]["params"]["changes"][0]["type"], 3);
}

#[test]
fn a_separate_program_lays_out_files_when_the_server_cannot() {
    let mut session = Session::new(Path::new("/work"));
    session.formats_files = true;
    session.began();
    let out = session.from_client(&setup("w1|a"));
    let done = answer_setup(&mut session, &out);
    assert_eq!(
        sent(&done.clients)[0]["result"]["capabilities"]["documentFormattingProvider"],
        true
    );
    session.from_client(&open("w1|a", "x=1\né"));
    let mut out = session.from_client(&from(
        "w1|a",
        json!({ "id": 9, "method": "textDocument/formatting",
            "params": { "textDocument": { "uri": URI } } }),
    ));
    assert!(out.server.is_empty());
    let job = out.format.pop().unwrap();
    let done = session.formatted(&job, Ok("x = 1\n".into()));
    let edit = &sent(&done.clients)[0]["result"][0];
    assert_eq!(edit["range"]["end"], json!({ "line": 1, "character": 1 }));
    assert_eq!(edit["newText"], "x = 1\n");
}

#[test]
fn addresses_work_for_every_kind_of_path() {
    for (path, uri) in [
        ("/Users/me/a b#c", "file:///Users/me/a%20b%23c"),
        (r"C:\Work\é", "file:///C:/Work/%C3%A9"),
        (r"\\?\C:\Work", "file:///C:/Work"),
        (r"\\server\share\x", "file://server/share/x"),
    ] {
        assert_eq!(path_to_uri(Path::new(path)), uri);
    }
}

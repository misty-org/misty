use super::*;

struct Fake(Mutex<HashMap<String, String>>, Mutex<Vec<Value>>);

impl Outside for Fake {
    fn ask<'a>(&'a self, _: &'a str, _: &'a str, rules: &'a str, text: String) -> Asked<'a> {
        let answer = if rules.contains("route") {
            r#"{"route": "b", "reasoning": "It fits."}"#.to_owned()
        } else {
            format!("You said {text}")
        };
        Box::pin(async move { Ok((answer, "Fake".to_owned())) })
    }
    fn agents(&self) -> Value {
        json!([])
    }
    fn next_time(&self, _: &str, _: &str, after: i64) -> Result<Option<i64>, String> {
        Ok(Some(after + 3_600_000))
    }
    fn secret(&self, name: &str) -> Option<String> {
        self.0.lock().unwrap().get(name).cloned()
    }
    fn set_secret(&self, name: &str, value: Option<&str>) -> Result<(), String> {
        let mut kept = self.0.lock().unwrap();
        match value {
            Some(value) => kept.insert(name.to_owned(), value.to_owned()),
            None => kept.remove(name),
        };
        Ok(())
    }
    fn tell(&self, event: Value) {
        self.1.lock().unwrap().push(event);
    }
}

fn folder(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("misty-workflows-{name}-{}", new_id()))
}

fn open(folder: &Path) -> (Workflows, Arc<Fake>) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let fake = Arc::new(Fake(Mutex::default(), Mutex::default()));
    (Workflows::open(folder, fake.clone()).unwrap(), fake)
}

fn block(id: &str, kind: &str, values: Value) -> (String, Value) {
    let made = json!({"id": id, "type": kind, "name": id, "position": {"x": 0, "y": 0}, "values": values, "enabled": true});
    (id.to_owned(), made)
}

fn workflow(blocks: Vec<(String, Value)>, edges: &[(&str, &str, &str)]) -> Value {
    let edges: Vec<Value> = edges
        .iter()
        .enumerate()
        .map(|(at, (source, handle, target))| {
            json!({"id": at.to_string(), "source": source, "sourceHandle": handle, "target": target})
        })
        .collect();
    json!({
        "id": "w", "name": "Test", "description": "", "folderId": null, "edges": edges, "variables": [], "locked": false,
        "blocks": blocks.into_iter().collect::<serde_json::Map<_, _>>(),
    })
}

async fn finish(all: &Workflows, run: &Value) -> Value {
    for _ in 0..400 {
        let seen = all
            .handle(json!({"do": "run.get", "run": run["id"]}))
            .await
            .unwrap();
        if !seen["endedAt"].is_null() {
            return seen;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("The run never ended.");
}

async fn run(all: &Workflows, made: Value, input: Value) -> Value {
    all.handle(json!({"do": "save", "workflow": made}))
        .await
        .unwrap();
    let run = all
        .handle(json!({"do": "run", "id": "w", "input": input}))
        .await
        .unwrap();
    finish(all, &run).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_runs_its_blocks_and_hides_its_secrets() {
    let (all, _) = open(&folder("runs"));
    all.handle(json!({"do": "secret.set", "name": "TOKEN", "value": "very-secret"}))
        .await
        .unwrap();
    let made = workflow(
        vec![
            block("start", "start", json!({})),
            block(
                "code",
                "function",
                json!({"code": "console.log('hi', {{TOKEN}}); return {sum: <start.a> + 1, url: new URL('/x?a=1', 'https://a.b').href, b: Buffer.from('hé').toString('base64')}"}),
            ),
            block(
                "say",
                "agent",
                json!({"messages": [{"role": "user", "content": "<code.result.sum>"}]}),
            ),
            block(
                "end",
                "response",
                json!({"data": "{\"said\": \"<say.content>\", \"of\": <code.result>}"}),
            ),
        ],
        &[
            ("start", "source", "code"),
            ("code", "source", "say"),
            ("say", "source", "end"),
        ],
    );
    let ended = run(&all, made, json!({"a": 2})).await;
    assert_eq!(ended["status"], "done", "{ended}");
    assert_eq!(ended["output"]["said"], "You said 3");
    assert_eq!(
        ended["output"]["of"],
        json!({"sum": 3, "url": "https://a.b/x?a=1", "b": "aMOp"})
    );
    let step = &ended["steps"][1];
    assert_eq!(step["logs"][0], "hi {{TOKEN}}");
    assert!(!ended.to_string().contains("very-secret"));
}

#[tokio::test(flavor = "multi_thread")]
async fn code_that_never_ends_is_stopped_and_private_addresses_are_refused() {
    let (all, _) = open(&folder("limits"));
    let code = |code: &str| {
        workflow(
            vec![
                block("start", "start", json!({})),
                block("code", "function", json!({"code": code, "timeout": "1"})),
            ],
            &[("start", "source", "code")],
        )
    };
    let ended = run(&all, code("while (true) {}"), json!({})).await;
    assert_eq!(ended["error"], "code: It took longer than 1 seconds.");
    let ended = run(&all, code("await new Promise(() => {})"), json!({})).await;
    assert_eq!(
        ended["error"],
        "code: It waits for something that never comes."
    );
    let ended = run(
        &all,
        code("return (await fetch('http://127.0.0.1:1')).status"),
        json!({}),
    )
    .await;
    assert!(
        ended["error"]
            .as_str()
            .unwrap()
            .contains("only reach public addresses"),
        "{ended}"
    );
    let ended = run(
        &all,
        code("return typeof __native + typeof process.env.HOME + typeof require"),
        json!({}),
    )
    .await;
    assert_eq!(ended["status"], "done");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_approval_waits_through_a_restart() {
    let place = folder("waits");
    let made = workflow(
        vec![
            block("start", "start", json!({})),
            block("first", "function", json!({"code": "return 41"})),
            block(
                "ok",
                "approval",
                json!({"message": "Go on?", "inputs": [{"id": "1", "name": "plus", "type": "number"}]}),
            ),
            block(
                "sum",
                "function",
                json!({"code": "return <first.result> + <ok.plus>"}),
            ),
        ],
        &[
            ("start", "source", "first"),
            ("first", "source", "ok"),
            ("ok", "source", "sum"),
        ],
    );
    let run = {
        let (all, _) = open(&place);
        all.handle(json!({"do": "save", "workflow": made}))
            .await
            .unwrap();
        let run = all.handle(json!({"do": "run", "id": "w"})).await.unwrap();
        for _ in 0..200 {
            let seen = all
                .handle(json!({"do": "run.get", "run": run["id"]}))
                .await
                .unwrap();
            if seen["status"] == "waiting" {
                assert_eq!(seen["questions"][0]["message"], "Go on?");
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        run
    };
    let (all, _) = open(&place);
    tokio::time::sleep(Duration::from_millis(400)).await;
    all.handle(json!({"do": "answer", "run": run["id"], "key": "ok", "answer": {"approved": true, "values": {"plus": "1"}}}))
        .await
        .unwrap();
    let ended = finish(&all, &run).await;
    assert_eq!(ended["output"]["result"], 42, "{ended}");
}

#[tokio::test(flavor = "multi_thread")]
async fn tables_and_knowledge_answer_what_they_hold() {
    let (all, _) = open(&folder("data"));
    let ask = |asked: Value| async { all.handle(asked).await.unwrap() };
    let table = ask(json!({"do": "table.save", "name": "Tasks", "columns": [{"name": "title", "type": "text"}, {"name": "size", "type": "number"}]})).await;
    ask(json!({"do": "table.add", "table": table["id"], "rows": [{"title": "Small", "size": "1"}, {"title": "Large", "size": 9}]})).await;
    let base = ask(json!({"do": "base.save", "name": "Notes"})).await;
    ask(json!({"do": "document.add", "base": base["id"], "name": "a.md", "content": "Whales are mammals.\n\nFish are not."})).await;
    let made = workflow(
        vec![
            block("start", "start", json!({})),
            block(
                "rows",
                "table",
                json!({"table": table["id"], "filter": "{\"size\": {\"$gt\": 2}}"}),
            ),
            block(
                "add",
                "table",
                json!({"operation": "upsert", "table": "tasks", "match": "title", "data": "{\"title\": \"Small\", \"size\": 3}"}),
            ),
            block(
                "find",
                "knowledge",
                json!({"knowledge": "Notes", "query": "is a whale a mammal?"}),
            ),
            block(
                "end",
                "response",
                json!({"data": "[<rows.rows>, <add.row.size>, <find.results>]"}),
            ),
        ],
        &[
            ("start", "source", "rows"),
            ("rows", "source", "add"),
            ("add", "source", "find"),
            ("find", "source", "end"),
        ],
    );
    let ended = run(&all, made, json!({})).await;
    assert_eq!(ended["status"], "done", "{ended}");
    assert_eq!(ended["output"][0][0]["title"], "Large");
    assert_eq!(ended["output"][1], 3.0);
    assert_eq!(ended["output"][2][0]["documentName"], "a.md");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_service_opens_in_the_runtime() {
    let list = parsed(pack::list());
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|service| service["type"].as_str())
        .collect();
    assert!(names.len() > 200);
    let (all, _) = open(&folder("services"));
    for part in names.chunks(12) {
        let mut runs = Vec::new();
        for (at, name) in part.iter().enumerate() {
            let mut made = workflow(
                vec![
                    block("start", "start", json!({})),
                    block("it", name, json!({"operation": "nothing"})),
                ],
                &[("start", "source", "it")],
            );
            made["id"] = json!(format!("w{at}"));
            all.handle(json!({"do": "save", "workflow": made}))
                .await
                .unwrap();
            runs.push((
                name,
                all.handle(json!({"do": "run", "id": format!("w{at}")}))
                    .await
                    .unwrap(),
            ));
        }
        for (name, started) in runs {
            let ended = finish(&all, &started).await;
            let why = ended["error"].as_str().unwrap_or_default().to_owned();
            assert!(
                !why.contains("not defined")
                    && !why.contains("resolving")
                    && !why.contains("memory")
                    && !why.contains("not a function"),
                "{name}: {why}"
            );
        }
    }
}

#[test]
fn a_large_answer_is_shortened_and_says_so() {
    let long = json!({ "a": "x".repeat(500_000), "list": vec![1; 50_000], "b": "short" });
    let short = fit(long, 50_000);
    assert!(short.to_string().len() <= 50_000);
    assert_eq!(short["b"], "short");
    assert!(short["a"]
        .as_str()
        .unwrap()
        .contains("500000 characters in all"));
}

fn heard(key: &str, who: triggers::Who) -> triggers::Happened {
    triggers::Happened {
        key: key.to_owned(),
        at: now(),
        title: "Someone asked".into(),
        who,
        output: json!({"text": "Fix it"}),
        about: json!({}),
        chat: None,
    }
}

/// A live workflow that listens to a chat, whose block is filled with an event by hand.
async fn listening(all: &Workflows) -> triggers::Trigger {
    let made = workflow(
        vec![
            block(
                "when",
                "chat_trigger",
                json!({"event": "any", "people": "ana@example.com"}),
            ),
            block(
                "end",
                "response",
                json!({"data": "{\"got\": \"<when.text>\"}"}),
            ),
        ],
        &[("when", "source", "end")],
    );
    all.handle(json!({"do": "save", "workflow": made}))
        .await
        .unwrap();
    all.handle(json!({"do": "deploy", "id": "w"}))
        .await
        .unwrap();
    all.0.store.trigger("w", "when").unwrap().unwrap()
}

async fn runs(all: &Workflows) -> Vec<Value> {
    let found = all.handle(json!({"do": "runs"})).await.unwrap();
    found.as_array().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn one_event_starts_one_run_and_only_for_listed_people() {
    use triggers::Who;
    let (all, _) = open(&folder("events"));
    let trigger = listening(&all).await;
    let ana = || Who::Person(vec!["U1".into(), "Ana@Example.com".into()]);
    all.0.happened(&trigger, vec![heard("one", ana())]).unwrap();
    all.0.happened(&trigger, vec![heard("one", ana())]).unwrap();
    all.0
        .happened(
            &trigger,
            vec![
                heard("two", Who::Person(vec!["U2".into()])),
                heard("three", Who::Unknown),
            ],
        )
        .unwrap();
    let started = runs(&all).await;
    assert_eq!(started.len(), 1, "{started:?}");
    assert_eq!(started[0]["trigger"], "finished");
    let ended = finish(&all, &started[0]).await;
    assert_eq!(ended["status"], "done", "{ended}");
    assert_eq!(ended["output"]["got"], "Fix it");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_workflow_starts_nothing_and_a_missed_event_waits_for_the_person() {
    use triggers::Who;
    let (all, _) = open(&folder("missed"));
    let trigger = listening(&all).await;
    all.0
        .store
        .run(
            "INSERT INTO away (from_at, to_at) VALUES (?1, ?2)",
            params![now() - 60_000, now() + 60_000],
        )
        .unwrap();
    all.0
        .happened(&trigger, vec![heard("one", Who::Nobody)])
        .unwrap();
    assert!(runs(&all).await.is_empty());
    let missed = all.handle(json!({"do": "missed"})).await.unwrap();
    assert_eq!(missed[0]["canRun"], true, "{missed}");
    all.handle(json!({"do": "missed.run", "events": [missed[0]]}))
        .await
        .unwrap();
    assert_eq!(runs(&all).await.len(), 1);
    all.handle(json!({"do": "pause", "id": "w", "paused": true}))
        .await
        .unwrap();
    assert!(all.0.store.trigger("w", "when").unwrap().is_none());
}

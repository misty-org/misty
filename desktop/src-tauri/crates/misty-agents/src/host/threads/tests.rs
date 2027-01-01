//! The queue, with a program that speaks like an agent and a database of its own.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Instant;

use super::*;
use crate::host::bots::bot_exchanges::relay::AgentRelayMessage;
use crate::host::mcp::mcp_server::HostMcpRun;
use crate::host::remote::remote_control::tests::{device_fixture, use_test_agent};

/// Writes down every message it gets and answers it, unless it is told to take its time. Then it works until it is
/// stopped.
const AGENT: &str = r#"#!/bin/sh
echo '{"type":"system","subtype":"init","session_id":"s","model":"haiku","tools":[],"mcp_servers":[]}'
while read -r line; do
  case "$line" in
    *'"interrupt"'*)
      id=$(printf '%s' "$line" | sed 's/.*"request_id":"\([^"]*\)".*/\1/')
      echo "{\"type\":\"control_response\",\"response\":{\"subtype\":\"success\",\"request_id\":\"$id\",\"response\":{}}}"
      echo '{"type":"result","subtype":"error_during_execution","is_error":true,"session_id":"s","usage":{"input_tokens":1,"output_tokens":1}}'
      continue ;;
    *'"type":"user"'*) ;;
    *) continue ;;
  esac
  printf '%s\n' "$line" >> "${0%/*}/heard"
  case "$line" in *"take your time"*) continue ;; esac
  case "$line" in *"ask me first"*)
    echo '{"type":"control_request","request_id":"q1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"make"},"tool_use_id":"t1"}}'
    continue ;;
  esac
  echo '{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"text","text":"Done."}]}}'
  echo '{"type":"result","subtype":"success","is_error":false,"result":"Done.","session_id":"s","usage":{"input_tokens":1,"output_tokens":1}}'
done
"#;

pub(crate) struct Queue {
    pub remote: Arc<RemoteControl>,
    pub runtime: tokio::runtime::Runtime,
    pub dir: Arc<tempfile::TempDir>,
}

impl Queue {
    pub(crate) fn new() -> Self {
        Self::on(Arc::new(tempfile::tempdir().unwrap()))
    }

    /// The host as it starts in a folder, which an earlier one may have worked in.
    fn on(dir: Arc<tempfile::TempDir>) -> Self {
        let queue = Self::still(dir);
        queue.gets_workers();
        queue
    }

    /// The same, but somebody else has all the workers.
    pub(crate) fn still(dir: Arc<tempfile::TempDir>) -> Self {
        let folder = dir.path().join("work");
        std::fs::create_dir_all(&folder).unwrap();
        let cli = dir.path().join("fake-claude");
        std::fs::write(&cli, AGENT).unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        // Nobody answers there, so this is a computer without a connection.
        let origin = "http://127.0.0.1:9";
        let (remote, _, _) = device_fixture(dir.path(), &runtime, origin, "owner");
        runtime.block_on(remote.threads.looked.notified());
        *lock(&remote.threads.store) = Some(Arc::new(TicketStore::at(dir.path().join("app.db"))));
        remote.threads.lose_workers(&runtime);
        // As when the host starts: what it was in the middle of is looked at before anything is taken.
        runtime.block_on(remote.settle_left_tickets());
        remote
            .realtime
            .keep(
                origin.into(),
                "owner".into(),
                "access".into(),
                "refresh".into(),
            )
            .unwrap();
        use_test_agent(&remote, dir.path(), &folder, cli);
        Self {
            remote,
            runtime,
            dir,
        }
    }

    pub(crate) fn gets_workers(&self) {
        self.remote.threads.give_workers();
    }

    fn store(&self) -> Arc<TicketStore> {
        self.remote.threads.store().unwrap()
    }

    pub(crate) fn ask(&self, ask: Value) -> Value {
        match self
            .runtime
            .block_on(self.remote.handle_threads(&ask.to_string()))
        {
            Ok(Reply::Json(answer)) => serde_json::from_str(&answer).unwrap(),
            other => panic!("{ask} was answered with {other:?}"),
        }
    }

    fn message(&self, id: &str, thread: &str, text: &str) -> Value {
        json!({
            "ask": "submit", "id": id, "account": "owner", "thread": thread, "engine": "claude",
            "folder": self.dir.path().join("work"), "shown": text, "text": text,
        })
    }

    pub(crate) fn say(&self, id: &str, thread: &str, text: &str) {
        self.ask(self.message(id, thread, text));
    }

    /// Saves a message and leaves the queue alone, as if the host stopped right after it.
    fn leave(&self, id: &str, thread: &str, text: &str) {
        let asked: Submit = serde_json::from_value(self.message(id, thread, text)).unwrap();
        let ticket = Ticket {
            id: asked.id,
            thread: asked.thread,
            engine: asked.engine,
            folder: asked.folder,
            started_by: "person".to_owned(),
            work: Work {
                shown: asked.shown,
                text: asked.text,
                ..Work::default()
            },
            ..self.remote.empty_ticket()
        };
        self.store().add(&ticket, &[], false).unwrap();
    }

    pub(crate) fn ticket(&self, id: &str) -> Value {
        self.store().get(id).unwrap().unwrap().told()
    }

    /// What the agent was told, in the order it was told it.
    pub(crate) fn heard(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.path().join("heard"))
            .unwrap_or_default()
            .lines()
            .map(|line| {
                let line: Value = serde_json::from_str(line).unwrap();
                let content = &line["message"]["content"];
                content
                    .as_str()
                    .or_else(|| content[0]["text"].as_str())
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect()
    }

    pub(crate) fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let began = Instant::now();
        while !done(self) {
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "never happened: {what}. The agent heard {:?}",
                self.heard()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub(crate) fn until_state(&self, id: &str, state: &str) {
        self.until(&format!("{id} is {state}"), |queue| {
            queue.ticket(id)["state"] == state
        });
    }
}

fn taken(store: &TicketStore) -> Option<String> {
    store
        .take_next("owner", false)
        .unwrap()
        .map(|ticket| ticket.id)
}

pub(crate) fn queue_without_workers() -> Queue {
    Queue::still(Arc::new(tempfile::tempdir().unwrap()))
}

#[test]
fn a_message_is_in_the_queue_before_anything_starts_and_only_once() {
    let queue = queue_without_workers();
    queue.say("a", "one", "first");
    queue.say("a", "one", "first, sent again");
    // Another program that opens the database sees it too, so it is there after a crash.
    let file = TicketStore::at(queue.dir.path().join("app.db"));
    let waiting = file.open("owner", None).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].state, State::Waiting);
    assert_eq!(waiting[0].work.text, "first");
    assert!(queue.heard().is_empty());
}

#[test]
fn a_message_that_cannot_be_saved_is_refused() {
    let queue = Queue::new();
    let folder: &Path = queue.dir.path();
    // A folder is where the database should be.
    *lock(&queue.remote.threads.store) = Some(Arc::new(TicketStore::at(folder.to_path_buf())));
    let message = queue.message("a", "one", "first").to_string();
    let answer = queue
        .runtime
        .block_on(queue.remote.handle_threads(&message));
    assert!(answer.is_err());
    assert!(queue.heard().is_empty());
}

#[test]
fn a_thread_has_one_message_at_a_time_and_threads_dont_wait_for_each_other() {
    let queue = queue_without_workers();
    for (id, thread) in [("a1", "a"), ("a2", "a"), ("b1", "b")] {
        queue.leave(id, thread, id);
    }
    let store = queue.store();
    assert_eq!(taken(&store).as_deref(), Some("a1"));
    assert_eq!(taken(&store).as_deref(), Some("b1"));
    for state in [State::Sending, State::Running, State::NeedsYou] {
        store.set_state("a1", state, "").unwrap();
        assert_eq!(taken(&store), None, "{state:?}");
    }
    store.set_state("a1", State::Done, "").unwrap();
    assert_eq!(taken(&store).as_deref(), Some("a2"));
}

#[test]
fn messages_go_in_the_order_the_person_puts_them() {
    let queue = queue_without_workers();
    for id in ["a", "b", "c", "d"] {
        queue.leave(id, "one", id);
    }
    queue.ask(json!({ "ask": "order", "thread": "one", "ids": ["d", "b"] }));
    let store = queue.store();
    let mut order = Vec::new();
    while let Some(id) = taken(&store) {
        store.set_state(&id, State::Done, "").unwrap();
        order.push(id);
    }
    assert_eq!(order, ["d", "b", "a", "c"]);
}

#[test]
fn a_message_waits_for_what_it_needs_and_for_its_time() {
    let queue = queue_without_workers();
    let store = queue.store();
    queue.leave("needed", "one", "first");
    let later = Ticket {
        id: "later".to_owned(),
        thread: "two".to_owned(),
        ..queue.remote.empty_ticket()
    };
    store.add(&later, &["needed".to_owned()], false).unwrap();
    let due = now_ms() + 60_000;
    let timed = Ticket {
        id: "timed".to_owned(),
        thread: "three".to_owned(),
        not_before: due,
        ..queue.remote.empty_ticket()
    };
    store.add(&timed, &[], false).unwrap();
    assert_eq!(taken(&store).as_deref(), Some("needed"));
    assert_eq!(taken(&store), None);
    assert_eq!(store.next_due("owner").unwrap(), Some(due));
    store.set_state("needed", State::Failed, "").unwrap();
    assert_eq!(taken(&store).as_deref(), Some("later"));
}

#[test]
fn a_message_that_has_to_wait_keeps_its_place() {
    let queue = queue_without_workers();
    let store = queue.store();
    queue.leave("first", "one", "first");
    queue.leave("second", "one", "second");
    assert_eq!(taken(&store).as_deref(), Some("first"));
    // It couldn't start and is tried again in a while. What was written after it doesn't go before it.
    store
        .wait_again("first", "not now", "", now_ms() + 60_000)
        .unwrap();
    assert_eq!(taken(&store), None);
    store.wait_again("first", "", "", 0).unwrap();
    assert_eq!(taken(&store).as_deref(), Some("first"));
    store.set_state("first", State::Done, "").unwrap();

    // What only goes on by itself later holds up nobody.
    let later = Ticket {
        id: "later".to_owned(),
        thread: "one".to_owned(),
        started_by: "limit_reset".to_owned(),
        not_before: now_ms() + 60_000,
        ..queue.remote.empty_ticket()
    };
    store.add(&later, &[], true).unwrap();
    assert_eq!(taken(&store).as_deref(), Some("second"));
}

#[test]
fn an_agent_gets_each_message_once_and_in_order() {
    let queue = Queue::new();
    for (id, text) in [("a", "first"), ("b", "second"), ("c", "third")] {
        queue.say(id, "one", text);
    }
    queue.until_state("c", "done");
    assert_eq!(queue.heard(), ["first", "second", "third"]);
    for id in ["a", "b"] {
        assert_eq!(queue.ticket(id)["state"], "done");
    }
}

#[test]
fn stop_holds_what_waits_until_the_person_goes_on() {
    let queue = Queue::new();
    queue.say("a", "one", "take your time");
    queue.say("b", "one", "second");
    queue.until("the agent works", |queue| {
        queue.heard().len() == 1 && queue.ticket("a")["state"] == "running"
    });
    assert_eq!(queue.ask(json!({ "ask": "stop", "id": "a" })), true);
    queue.until_state("a", "stopped");
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(queue.ticket("b")["state"], "waiting");
    assert_eq!(queue.ticket("b")["held"], "paused");
    assert_eq!(queue.heard().len(), 1);
    // What they write now goes first, and then the one that waited.
    queue.say("c", "one", "third");
    queue.until_state("b", "done");
    let heard = queue.heard();
    assert_eq!(heard.len(), 3);
    assert!(heard[1].ends_with("third"), "{heard:?}");
    assert!(heard[2].ends_with("second"), "{heard:?}");
}

#[test]
fn a_message_stopped_while_it_waits_never_reaches_the_agent() {
    let queue = Queue::new();
    queue.say("a", "one", "take your time");
    queue.say("b", "one", "second");
    queue.until("the agent works", |queue| queue.heard().len() == 1);
    assert_eq!(queue.ask(json!({ "ask": "stop", "id": "b" })), true);
    assert_eq!(queue.ticket("b")["state"], "stopped");
    queue.until_state("a", "running");
    queue.ask(json!({ "ask": "stop", "id": "a" }));
    queue.until_state("a", "stopped");
    assert_eq!(queue.heard().len(), 1);
}

#[test]
fn after_a_crash_nothing_is_lost_and_nothing_runs_twice() {
    let before = queue_without_workers();
    let store = before.store();
    // One had reached its agent, one was only being looked at, and one still waited behind the first.
    before.leave("running", "one", "was running");
    before.leave("behind", "one", "waits behind it");
    before.leave("checking", "two", "was looked at");
    assert_eq!(taken(&store).as_deref(), Some("running"));
    assert_eq!(taken(&store).as_deref(), Some("checking"));
    store.set_state("running", State::Running, "").unwrap();
    let dir = before.dir.clone();
    drop((store, before));

    let after = Queue::on(dir);
    after.until_state("checking", "done");
    // Nobody knows how that one ended, so it says so and the person decides what goes on.
    assert_eq!(after.ticket("running")["state"], "unknown");
    assert_eq!(after.ticket("behind")["state"], "waiting");
    assert_eq!(after.ticket("behind")["held"], "paused");
    assert_eq!(after.heard(), ["was looked at"]);
    after.ask(json!({ "ask": "hold", "thread": "one", "held": false }));
    after.until_state("behind", "done");
    assert_eq!(after.heard().len(), 2);
}

#[test]
fn what_a_crash_left_open_is_settled_once_the_database_can_be_read() {
    let before = Queue::still(Arc::new(tempfile::tempdir().unwrap()));
    before.leave("m1", "chat-1", "Hello");
    before.leave("m2", "chat-1", "And then?");
    let store = before.store();
    store.set_state("m1", State::Running, "").unwrap();

    // The program starts again, and something is in the way of its database.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("misty.db")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (remote, _, _) = device_fixture(dir.path(), &runtime, "http://127.0.0.1:9", "owner");
    runtime.block_on(remote.threads.looked.notified());
    assert!(remote.threads.store().is_err());

    *lock(&remote.threads.store) = Some(store.clone());
    remote.threads.poke();
    runtime.block_on(remote.threads.looked.notified());
    let state = |id: &str| store.get(id).unwrap().unwrap().state;
    assert_eq!(state("m1"), State::Unknown);
    assert_eq!(state("m2"), State::Waiting);
}

#[test]
fn a_stop_that_a_crash_cut_short_is_still_a_stop() {
    let before = queue_without_workers();
    before.leave("a", "one", "never mind");
    before
        .store()
        .change_waiting("a", |ticket| "stopped".clone_into(&mut ticket.held))
        .unwrap();
    let dir = before.dir.clone();
    drop(before);
    let after = Queue::on(dir);
    assert_eq!(after.ticket("a")["state"], "stopped");
    assert!(after.heard().is_empty());
}

#[test]
fn a_chat_that_begins_without_a_connection_keeps_its_spaces() {
    let queue = queue_without_workers();
    let mut message = queue.message("a", "one", "take your time");
    message["run"] = serde_json::to_value(AgentRun {
        space_ids: vec!["sp-1".to_owned()],
        ..AgentRun::default()
    })
    .unwrap();
    queue.ask(message);
    queue.gets_workers();
    queue.until_state("a", "running");
    // An empty list would be every Space, for its tools and for the agents it starts once it is connected.
    let run = queue.remote.mcp_server.run_by_id("a").unwrap();
    assert_eq!(run.card.allowed_spaces, ["sp-1"]);
    let known = queue.remote.wakes.load_chat_wake_context("one").unwrap();
    assert_eq!(known.unwrap().space_ids, ["sp-1"]);
}

/// An agent that works in a chat here, as its tools know it.
pub(crate) fn agent_in(thread: &str) -> HostMcpRun {
    HostMcpRun {
        run_token: format!("token-{thread}"),
        job_id: format!("run-{thread}"),
        bot_id: String::new(),
        session_id: thread.to_owned(),
        provider: "codex".to_owned(),
        caller: crate::tools::CallerKind::OrdinaryChat,
        mode: crate::tools::PermissionMode::Ask,
        card: crate::tools::BotCardScope::default(),
        daily_minutes_limit: 0,
        daily_usd_limit_cents: 0,
        run_pass_token: String::new(),
        api_base: None,
        active_job: None,
        allowed_tools: None,
        script_is_approved: false,
        origin_kind: "user".to_owned(),
        parent_job_id: String::new(),
        family_id: String::new(),
        depth: 0,
        inside_ask_turn: false,
    }
}

fn relayed(id: &str, to: &str, body: &str) -> AgentRelayMessage {
    serde_json::from_value(json!({
        "id": id, "from_device_id": "dev-laptop", "from_conversation_id": "far", "from_label": "claude",
        "to_device_id": "here", "to_conversation_id": to, "body": body, "status": "delivered",
    }))
    .unwrap()
}

#[test]
fn an_agents_message_is_saved_waits_survives_a_crash_and_is_held_by_stop() {
    let before = queue_without_workers();
    before.say("a", "two", "take your time");
    let one = agent_in("one");
    let send = |to: &str| {
        let named = [to];
        let sent = before
            .remote
            .message_chat(&one, &named, "please look", None);
        before.runtime.block_on(sent)
    };
    assert!(send("nobody").is_err());
    assert!(send("one").is_err());
    let sent = send("two").unwrap();
    assert_eq!(sent["status"], "queued");
    let id = sent["turn_id"].as_str().unwrap().to_owned();
    // It is in the queue, with who wrote it and for whom they work. A chat is also known by one of its messages.
    let saved = before.ticket(&id);
    assert_eq!(saved["state"], "waiting");
    assert_eq!(saved["thread"], "two");
    assert_eq!(saved["startedBy"], "message");
    assert_eq!(saved["writtenBy"]["human"], "owner");
    assert_eq!(saved["writtenBy"]["agent"]["thread"], "one");
    let far = relayed("far-1", "a", "from afar");
    before.remote.take_relayed_message(&far).unwrap();
    before.remote.take_relayed_message(&far).unwrap();
    assert_eq!(before.ticket("far-1")["device"], "dev-laptop");
    // Nobody here knows what the agent over there had read.
    let far = before.store().get("far-1").unwrap().unwrap();
    assert!(far.work.sources.taint_outside);
    assert_eq!(before.store().open("owner", None).unwrap().len(), 3);
    assert!(before.heard().is_empty());
    let dir = before.dir.clone();
    drop(before);

    let after = Queue::on(dir);
    after.until("the agent works", |queue| {
        queue.heard().len() == 1 && queue.ticket("a")["state"] == "running"
    });
    assert_eq!(after.ticket(&id)["state"], "waiting");
    // Stop holds them, and so it does one that comes later. An agent can't start a chat again that was stopped.
    after.ask(json!({ "ask": "stop", "id": "a" }));
    after.until_state("a", "stopped");
    after
        .remote
        .take_relayed_message(&relayed("far-2", "two", "one more"))
        .unwrap();
    std::thread::sleep(Duration::from_millis(400));
    for id in [id.as_str(), "far-1", "far-2"] {
        assert_eq!(after.ticket(id)["held"], "paused", "{id}");
    }
    assert_eq!(after.heard().len(), 1);
    after.ask(json!({ "ask": "hold", "thread": "two", "held": false }));
    after.until_state("far-2", "done");
    let heard = after.heard();
    assert_eq!(heard.len(), 4, "{heard:?}");
    assert!(heard[1].contains("<written_by>") && heard[1].contains("please look"));
    assert!(heard[2].contains("from afar") && heard[3].contains("one more"));

    // Whoever waits for the answer gets it.
    let wait = Some(Duration::from_secs(10));
    let one = agent_in("one");
    let asked = after
        .remote
        .message_chat(&one, &["two"], "what did you find?", wait);
    let answer = after.runtime.block_on(asked).unwrap();
    assert_eq!(answer["status"], "replied", "{answer}");
    assert_eq!(answer["reply_body"], "Done.");
}

#[test]
fn an_agent_cant_start_a_chat_again_that_the_person_stopped() {
    let queue = Queue::new();
    queue.say("a", "two", "take your time");
    queue.until_state("a", "running");
    queue.ask(json!({ "ask": "stop", "id": "a" }));
    queue.until_state("a", "stopped");
    // Nothing waited there, so nothing else says that it was stopped.
    let one = agent_in("one");
    let sent = queue.remote.message_chat(&one, &["two"], "go on", None);
    let sent = queue.runtime.block_on(sent).unwrap();
    let id = sent["turn_id"].as_str().unwrap();
    assert_eq!(queue.ticket(id)["held"], "paused");
    queue.say("b", "two", "now this");
    queue.until_state(id, "done");
    assert_eq!(queue.heard().len(), 3);
}

#[test]
fn a_chat_that_isnt_open_gets_an_agents_message_after_a_restart() {
    let before = Queue::new();
    before.say("a", "two", "first");
    before.until_state("a", "done");
    let dir = before.dir.clone();
    drop(before);
    let after = Queue::on(dir);
    let one = agent_in("one");
    for name in ["two", "a"] {
        let named = [name];
        let sent = after.remote.message_chat(&one, &named, "go on", None);
        let sent = after.runtime.block_on(sent).unwrap();
        after.until_state(sent["turn_id"].as_str().unwrap(), "done");
    }
}

#[test]
fn a_run_that_the_server_refuses_late_ends_and_says_why() {
    let queue = Queue::new();
    for (code, state) in [("limit_reached", "failed"), ("stopped", "stopped")] {
        queue.say(code, code, "take your time");
        queue.until_state(code, "running");
        let answer = queue.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            Err((code, "This job has used up its limit.".to_owned()))
        });
        {
            let _here = queue.runtime.enter();
            let token = "token".to_owned();
            queue
                .remote
                .take_answer_later(token, code.to_owned(), answer);
        }
        queue.until_state(code, state);
    }
    assert!(queue.ticket("limit_reached")["why"]
        .as_str()
        .unwrap()
        .contains("used up its limit"));
}

#[test]
fn an_agent_that_asks_while_no_app_is_open_says_so_on_the_computer() {
    let queue = Queue::new();
    queue.say("a", "one", "ask me first");
    queue.until_state("a", "needs_you");
    let notices = queue.remote.runs.notices();
    queue.until("the person hears of it", |_| {
        notices.told().iter().any(|key| key.ends_with(":waiting"))
    });
}

#[test]
fn agents_cant_keep_each_other_going_without_their_person() {
    let queue = queue_without_workers();
    queue.say("one", "one", "ask the other");
    queue.say("two", "two", "answer the first");
    let write = |from: &str, run: &str, to: &str| {
        let config = HostMcpRun {
            job_id: run.to_owned(),
            ..agent_in(from)
        };
        let named = [to];
        let sent = queue.remote.message_chat(&config, &named, "and you?", None);
        let sent = queue.runtime.block_on(sent);
        sent.map(|sent| sent["turn_id"].as_str().unwrap().to_owned())
    };
    let (mut from, mut to, mut run) = ("one", "two", "one".to_owned());
    for _ in 0..messages::MOST_HOPS {
        run = write(from, &run, to).unwrap();
        (from, to) = (to, from);
    }
    let refused = write(from, &run, to).unwrap_err();
    assert!(refused.contains("without their person"), "{refused}");
    // What the chat goes on with by itself counts from there too, and what the person writes starts afresh.
    let news = queue.remote.next_in_thread(from, "an agent is done");
    queue
        .store()
        .add(
            &Ticket {
                id: "news".to_owned(),
                ..news.unwrap()
            },
            &[],
            false,
        )
        .unwrap();
    assert!(write(from, "news", to).is_err());
    queue.say("again", from, "once more");
    assert!(write(from, "again", to).is_ok());
}

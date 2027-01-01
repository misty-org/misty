use super::super::bot_questions::tests::{has_no_workers, until};
use super::super::tests::agent_in;
use super::*;
use crate::host::bots::bot_exchanges::relay::AgentRelayMessage;
use crate::host::mcp::mcp_server::OwnerQuestion;
use crate::host::remote::remote_control::queued::tests::World;

fn ticket(world: &World, id: &str) -> Ticket {
    let store = world.remote.threads.store().unwrap();
    store.get(id).unwrap().unwrap()
}

fn let_workers_go(world: &World) {
    world.remote.threads.give_workers();
}

/// The Bot is in the middle of a job, and this is what its tools go by.
fn bot_at_work(world: &World) -> HostMcpRun {
    let project = ("ws-1".to_owned(), world.folder().to_path_buf());
    let folders = &world.remote.project_bridge.folders;
    folders.link(vec![project.1.clone()], None).unwrap();
    folders.place([project].into()).unwrap();
    world.queue(world.bot("first", "take your time"));
    world.read();
    until("the Bot works", || world.agent_heard().len() == 1);
    let store = world.remote.threads.store().unwrap();
    let job = store.get("queued_first").unwrap().unwrap();
    let run = world.remote.mcp_server.run_by_id("first");
    run.or_else(|| world.remote.mcp_server.run_by_id(&job.id))
        .expect("the Bot has its tools")
}

fn start(world: &World, config: &HostMcpRun, tasks: &[&str]) -> Result<Vec<String>, String> {
    let agents: Vec<Value> = tasks
        .iter()
        .map(|task| json!({ "agent": "claude", "title": task, "task": task }))
        .collect();
    let plan = world
        .remote
        .plan_agents(config, &json!({ "tasks": agents }))?;
    let started = world.remote.start_ticket_agents(config, plan);
    let started = world.runtime.block_on(started)?;
    let ids = started["agents"].as_array().unwrap().iter();
    Ok(ids
        .map(|agent| agent["id"].as_str().unwrap().to_owned())
        .collect())
}

fn write(world: &World, config: &HostMcpRun, to: &str, text: &str) -> Result<Value, String> {
    let named = [to];
    let sent = world.remote.message_chat(config, &named, text, None);
    world.runtime.block_on(sent)
}

/// What its tools go by while it works, which has to be no more than what the Bot has.
fn counts_as_the_bot(world: &World, id: &str) {
    let run = world.remote.mcp_server.run_by_id(id).unwrap();
    assert_eq!(run.bot_over_it(), "bot-1");
    assert_eq!(run.card.allowed_spaces, ["sp-1"]);
    assert_eq!(run.mode, PermissionMode::Ask);
    let tools = run.allowed_tools.unwrap();
    assert!(!tools.is_empty());
    for never in [
        "agents.start",
        "agents.send_message",
        "worktree.remove",
        "app.settings_update",
    ] {
        assert!(!tools.contains(&never.to_owned()), "{never}");
    }
}

#[test]
fn an_agent_of_a_bot_is_saved_waits_survives_a_crash_and_is_held_by_stop() {
    let mut world = World::new();
    let bot = bot_at_work(&world);
    has_no_workers(&world);
    let tasks = [
        "look around, take your time",
        "never mind this",
        "count the files",
    ];
    let ids = start(&world, &bot, &tasks).unwrap();
    for id in &ids {
        // It is in the queue before anything is started for it.
        let saved = ticket(&world, id);
        assert_eq!((saved.state, saved.is_hidden()), (State::Waiting, false));
        assert_eq!(saved.bot_over_it().unwrap().bot, "bot-1");
        assert_eq!(
            (saved.parent.as_str(), saved.work.own_family.as_str()),
            (bot.job_id.as_str(), bot.family())
        );
    }
    assert!(world.remote.agents_work_for("bot-1", bot.family()));
    until("the Bot's own job is done", || {
        ticket(&world, "queued_first").state == State::Done
    });
    // Only a Bot that works can start more.
    assert!(start(&world, &bot, &["one more"]).is_err());
    assert_eq!(world.agent_heard().len(), 1);

    // One that is stopped while it waits never starts. The others begin after a restart.
    world
        .runtime
        .block_on(world.remote.stop_ticket_of_run(&ids[1]));
    world.restart();
    world.remote.threads.poke();
    until("they work", || {
        world
            .agent_heard()
            .iter()
            .any(|line| line.contains("look around"))
    });
    counts_as_the_bot(&world, &ids[0]);
    let hears_of =
        |world: &World, id: &str| world.agent_heard().iter().any(|line| line.contains(id));
    until("the last one is done", || {
        ticket(&world, &ids[2]).state == State::Done
    });
    until("the Bot hears of it", || hears_of(&world, &ids[2]));

    // The program stops in the middle of the first. It isn't done again, and the Bot hears of that too.
    world.restart();
    world.remote.threads.poke();
    until("it is over", || {
        ticket(&world, &ids[0]).state == State::Unknown
    });
    until("the Bot goes on", || hears_of(&world, &ids[0]));
    assert_eq!(ticket(&world, &ids[1]).state, State::Stopped);
    assert!(!world
        .agent_heard()
        .iter()
        .any(|line| line.contains("never mind this")));
    assert!(!world.remote.agents_work_for("bot-1", bot.family()));
}

#[test]
fn an_agent_writes_to_a_bots_agent_within_its_own_rights() {
    let world = World::new();
    let bot = bot_at_work(&world);
    has_no_workers(&world);
    let id = start(&world, &bot, &["count the files"]).unwrap().remove(0);
    let one = HostMcpRun {
        mode: PermissionMode::Bypass,
        ..agent_in("one")
    };
    world.remote.mcp_server.register_run(one.clone());
    let sent = write(&world, &one, &id, "only the small ones").unwrap();
    let message = ticket(&world, sent["turn_id"].as_str().unwrap());
    assert_eq!(message.state, State::Waiting);
    assert_eq!(message.thread, ticket(&world, &id).thread);
    // It does this for the chat, as the Bot's agent that it is.
    assert_eq!(
        (message.parent.as_str(), message.work.own_family.as_str()),
        ("run-one", "run-one")
    );
    assert_eq!(message.bot_over_it().unwrap().bot, "bot-1");
    assert_eq!(message.setup.run.mode, mode_to_str(PermissionMode::Ask));
    assert!(message.shown_in().is_none());

    let_workers_go(&world);
    until("the message is done", || {
        ticket(&world, &message.id).state == State::Done
    });
    let heard = world.agent_heard();
    let at = |text: &str| heard.iter().position(|line| line.contains(text)).unwrap();
    assert!(
        at("count the files") < at("only the small ones"),
        "{heard:?}"
    );

    // Its owner can turn off that agents hand work to Bots, and that counts here too.
    let off = World::new();
    lock(&off.server).bots_off = true;
    let bot = bot_at_work(&off);
    has_no_workers(&off);
    let id = start(&off, &bot, &["count the files"]).unwrap().remove(0);
    off.remote.mcp_server.register_run(one.clone());
    let refused = write(&off, &one, &id, "hi").unwrap_err();
    assert!(refused.contains("is off"), "{refused}");
}

#[test]
fn an_agent_a_bot_starts_on_another_computer_counts_as_that_bot_there() {
    let mut world = World::new();
    has_no_workers(&world);
    let here = world.remote.own_device_id();
    let asked = |world: &World, id: &str, payload: Value| {
        let message: AgentRelayMessage = serde_json::from_value(json!({
            "id": id, "from_device_id": here, "from_conversation_id": "far", "from_label": "claude",
            "to_device_id": here, "to_conversation_id": "", "body": "", "status": "delivered",
        }))
        .unwrap();
        let remote = &world.remote;
        let handled = remote.handle_remote_agent_spawn(&message, &payload, &here);
        world.runtime.block_on(handled);
        remote.threads.store().unwrap().get(id).unwrap()
    };
    let task = |bot: &str| {
        json!({
            "agent": "claude", "title": "Count", "task": "count the files", "target_folder": world.folder(),
            "parent_conversation_id": "bot-1", "parent_run_id": "far-job", "depth": 1,
            "space_ids": ["sp-1", "sp-2"], "bot_id": bot,
        })
    };
    let (good, unknown, plain) = (task("bot-1"), task("bot-9"), task(""));
    // Nothing is started for a Bot whose card can't be read.
    assert!(asked(&world, "relay_0", unknown).is_none());
    let saved = asked(&world, "relay_1", good.clone()).unwrap();
    assert_eq!(saved.state, State::Waiting);
    assert_eq!(saved.bot_over_it().unwrap().bot, "bot-1");
    // Nobody said what its task was written from, so it counts as text from outside.
    assert!(saved.work.sources.taint_outside);
    // The same request again starts nothing twice, and one for a chat is an ordinary agent with its limits.
    asked(&world, "relay_1", good);
    assert_eq!(world.remote.open_bot_agents().len(), 1);
    let chats = asked(&world, "relay_2", plain).unwrap();
    assert!(chats.bot_over_it().is_none() && chats.setup.locked);

    world
        .runtime
        .block_on(world.remote.stop_ticket_of_run("relay_2"));
    world.restart();
    world.remote.threads.poke();
    until("it works", || {
        ticket(&world, "relay_1").state == State::Running
    });
    until("it has its tools", || {
        world.remote.mcp_server.run_by_id("relay_1").is_some()
    });
    counts_as_the_bot(&world, "relay_1");
    until("it is done", || {
        ticket(&world, "relay_1").state == State::Done
    });
    assert_eq!(ticket(&world, "relay_2").state, State::Stopped);
    assert_eq!(world.agent_heard().len(), 1);
}

#[test]
fn what_an_agent_wants_to_do_is_asked_of_the_owner_and_waits() {
    let world = World::new();
    let bot = bot_at_work(&world);
    let ids = start(&world, &bot, &["ask me first", "ask me first, please"]).unwrap();
    let asked = |id: &str| {
        let server = lock(&world.server);
        let mut asked = server.questions.values();
        asked.find(|asked| asked["job_id"] == id).cloned()
    };
    for id in &ids {
        until("the owner is asked", || asked(id).is_some());
        until("it waits", || ticket(&world, id).state == State::NeedsYou);
        let question = asked(id).unwrap();
        assert_eq!(
            (&question["action"], &question["audience"]),
            (&json!("agents.permission"), &json!("owner"))
        );
        assert!(question["details_json"]["Wants to"]
            .as_str()
            .is_some_and(|wants| !wants.is_empty()));
    }
    let answers = || {
        let heard = world.agent_heard().into_iter();
        let answers = heard.filter(|line| line.contains("control_response"));
        answers.collect::<Vec<_>>()
    };
    assert!(answers().is_empty());
    // A yes counts only with the signature of one of the owner's devices.
    let id_of = |id: &str| asked(id).unwrap()["id"].as_str().unwrap().to_owned();
    world.answer(&id_of(&ids[0]), "allowed_once", false);
    until("it is done", || {
        ticket(&world, &ids[0]).state == State::Done
    });
    assert!(
        answers()[0].contains(r#""behavior":"deny""#),
        "{:?}",
        answers()
    );
    world.answer(&id_of(&ids[1]), "allowed_once", true);
    until("the other one is done", || {
        ticket(&world, &ids[1]).state == State::Done
    });
    assert!(
        answers()[1].contains(r#""behavior":"allow""#),
        "{:?}",
        answers()
    );
}

#[test]
fn a_tool_that_waits_for_its_person_says_so_on_the_computer() {
    let world = World::new();
    let bot = bot_at_work(&world);
    let server = Arc::clone(&world.remote.mcp_server);
    let run = bot.job_id.clone();
    world.runtime.spawn(async move {
        let question = OwnerQuestion {
            kind: "approval".to_owned(),
            action: "spaces.message_send".to_owned(),
            summary: "Send “Ana comes”?".to_owned(),
            details: json!({}),
            audience: "space".to_owned(),
            taint_sources: Vec::new(),
            page: "social".to_owned(),
            rule: "send".to_owned(),
            space_id: "sp-1".to_owned(),
            place: String::new(),
        };
        server.ask_owner(&bot, "q_ana", &question).await
    });
    let waits = format!("{run}:waiting");
    until("the person hears of it", || {
        world.remote.runs.notices().told().contains(&waits)
    });
}

#[test]
fn an_agent_that_never_ends_is_stopped_and_the_bot_hears_why() {
    let world = World::new();
    let bot = bot_at_work(&world);
    let id = start(&world, &bot, &["never stop"]).unwrap().remove(0);
    until("it is given up", || {
        ticket(&world, &id).state == State::Failed
    });
    assert_eq!(ticket(&world, &id).why, TOO_LONG);
    until("its program is closed", || {
        world
            .remote
            .engines
            .list()
            .iter()
            .all(|open| open.session != ticket(&world, &id).session_key())
    });
    until("the Bot hears why", || {
        world
            .agent_heard()
            .iter()
            .any(|line| line.contains(TOO_LONG))
    });
}

#[test]
fn what_an_agent_costs_counts_for_its_bot() {
    let world = World::new();
    let spent = || {
        let today = crate::host::bots::bot_jobs::today_day_key();
        let used = world.remote.local_db.daily_usage("bot-1", &today);
        used.unwrap().cost_cents
    };
    let bot = bot_at_work(&world);
    start(&world, &bot, &["costs money"]).unwrap();
    until("it counts for the Bot's job", || spent() == 150);
    // The Bot may be done long before its agent is.
    until("the Bot rests", || {
        world.remote.active_jobs.all_sessions().is_empty()
    });
    world.queue(world.bot("second", "take your time"));
    world.read();
    until("the Bot works", || {
        world.remote.mcp_server.run_by_id("queued_second").is_some()
    });
    has_no_workers(&world);
    let bot = world.remote.mcp_server.run_by_id("queued_second").unwrap();
    start(&world, &bot, &["this costs money too"]).unwrap();
    until("the Bot is done", || {
        ticket(&world, "queued_second").state == State::Done
    });
    let_workers_go(&world);
    until("it counts for the Bot", || spent() == 300);
}

#[test]
fn an_agents_chat_is_kept_on_the_server() {
    let world = World::new();
    let bot = bot_at_work(&world);
    let id = start(&world, &bot, &["count the files"]).unwrap().remove(0);
    let kept = |path: &str, says: &str| {
        let server = lock(&world.server);
        let mut kept = server.kept.iter();
        kept.any(|(at, body)| at.contains(path) && body.to_string().contains(says))
    };
    until("it has a thread", || {
        kept("/me/workspaces/ws-1/threads", &format!("thr_{id}"))
    });
    until("its turn is there", || {
        let path = format!("/me/agent-sessions/chat_{id}/turns");
        kept(&path, "count the files") && kept(&path, "Done.") && kept(&path, "completed")
    });
    // The owner sees who started it.
    assert!(kept("/me/workspaces/ws-1/threads", r#""bot_id":"bot-1""#));
}

#[test]
fn stop_all_bots_ends_an_agent_that_works() {
    let world = World::new();
    let bot = bot_at_work(&world);
    let id = start(&world, &bot, &["never stop"]).unwrap().remove(0);
    until("it works", || world.agent_heard().len() == 2);
    until("it has its tools", || {
        world.remote.mcp_server.run_by_id(&id).is_some()
    });
    world
        .runtime
        .block_on(world.remote.stop_all_bots())
        .unwrap();
    assert!(world.remote.mcp_server.run_by_id(&id).is_none());
    until("it is over", || ticket(&world, &id).state == State::Stopped);
    until("every program is closed", || {
        world.remote.engines.list().is_empty()
    });
    assert!(!world.remote.agents_work_for("bot-1", bot.family()));
    // Nothing of it goes on, and the Bot isn't woken with news of it.
    assert!(start(&world, &bot, &["one more"]).is_err());
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(world.agent_heard().len(), 2);
}

#[test]
fn an_agent_that_waited_goes_by_the_card_as_it_is_now() {
    let world = World::new();
    world.change_card(|card| {
        card["allowed_spaces"] = json!(["sp-1", "sp-2"]);
        card["allowed_network_hosts"] = json!(["example.com"]);
    });
    let bot = bot_at_work(&world);
    has_no_workers(&world);
    let id = start(&world, &bot, &["take your time"]).unwrap().remove(0);
    // Its owner takes a Space and a website off the card before the agent's turn comes.
    world.change_card(|card| {
        card["allowed_spaces"] = json!(["sp-1"]);
        card["allowed_network_hosts"] = json!([]);
    });
    let_workers_go(&world);
    until("it has its tools", || {
        world.remote.mcp_server.run_by_id(&id).is_some()
    });
    let run = world.remote.mcp_server.run_by_id(&id).unwrap();
    assert_eq!(run.card.allowed_spaces, ["sp-1"]);
    assert!(run.card.allowed_network_hosts.is_empty());

    // And one whose folder is off the card doesn't start at all.
    until("the Bot is done", || {
        world.remote.active_jobs.all_sessions().is_empty()
    });
    world.queue(world.bot("second", "take your time"));
    world.read();
    until("the Bot works", || {
        world.remote.mcp_server.run_by_id("queued_second").is_some()
    });
    has_no_workers(&world);
    let bot = world.remote.mcp_server.run_by_id("queued_second").unwrap();
    let id = start(&world, &bot, &["never mind this"]).unwrap().remove(0);
    world.change_card(|card| card["allowed_projects"] = json!([]));
    let_workers_go(&world);
    until("it is refused", || {
        ticket(&world, &id).state == State::Failed
    });
    assert!(!world
        .agent_heard()
        .iter()
        .any(|line| line.contains("never mind this")));
}

#[test]
fn an_agents_thread_finds_a_free_name() {
    let names: Vec<String> = thread_names("Count", "thr_agent_abcdef").collect();
    assert_eq!(names[..2], ["Count", "Count 2"]);
    assert_eq!(names.last().unwrap(), "Count fedcba");
}

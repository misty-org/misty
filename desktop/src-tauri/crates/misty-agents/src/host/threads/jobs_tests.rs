use super::super::bot_questions::tests::{has_no_workers, until};
use super::super::tests::agent_in;
use super::*;
use crate::host::remote::remote_control::queued::tests::World;

fn jobs(world: &World) -> Vec<Ticket> {
    let open = world.remote.threads.store().unwrap().open("owner", None);
    let mut open = open.unwrap();
    open.retain(|ticket| ticket.setup.job.is_some());
    open
}

fn ticket(world: &World, id: &str) -> Ticket {
    let store = world.remote.threads.store().unwrap();
    store.get(id).unwrap().unwrap()
}

fn let_workers_go(world: &World) {
    world.remote.threads.give_workers();
}

#[test]
fn busy_chats_dont_hold_up_a_bot() {
    let world = World::new();
    let chats = world.remote.threads.workers.clone();
    let places = u32::try_from(super::super::WORKERS).unwrap();
    let all = world.runtime.block_on(chats.acquire_many_owned(places));
    world.queue(world.bot("first", "count the files"));
    world.read();
    until("it is done", || {
        world.agent_heard().len() == 1 && jobs(&world).is_empty()
    });
    drop(all);
}

/// An agent in a chat here that may do what the Bot may.
fn chat() -> HostMcpRun {
    HostMcpRun {
        mode: PermissionMode::Bypass,
        ..agent_in("one")
    }
}

fn write(
    world: &World,
    config: &HostMcpRun,
    text: &str,
    wait: Option<Duration>,
) -> Result<Value, String> {
    let sent = world.remote.message_chat(config, &["bot-1"], text, wait);
    world.runtime.block_on(sent)
}

#[test]
fn a_bots_job_is_saved_waits_survives_a_crash_and_is_held_by_stop() {
    let mut world = World::new();
    has_no_workers(&world);
    world.queue(world.bot("first", "take your time"));
    world.read();
    until("it is saved", || jobs(&world).len() == 1);
    // It is in the queue before its card is read or anything is started for it.
    let saved = jobs(&world).remove(0);
    assert_eq!(
        (saved.id.as_str(), saved.state),
        ("queued_first", State::Waiting)
    );
    assert_eq!(saved.thread, "bot-1");
    assert!(saved.is_hidden());
    assert_eq!(world.server_heard(), ["take first"]);
    assert!(world.agent_heard().is_empty());

    // What comes next waits its turn in the same conversation, also over a restart.
    world
        .remote
        .add_news_job(
            "wake_1",
            "bot-1",
            "bot-1",
            "fam",
            "the tests are done",
            WakeSources::default(),
        )
        .unwrap();
    world.restart();
    world.remote.threads.poke();
    until("the Bot works", || {
        ticket(&world, "queued_first").state == State::Running
    });
    assert_eq!(ticket(&world, "wake_1").state, State::Waiting);
    until("the server knows", || {
        world.server_heard().contains(&"finish first".to_owned())
    });
    until("the Bot heard it", || world.agent_heard().len() == 1);

    // The program stops in the middle. Nobody knows how far that job got, so it isn't done again. The next one is.
    world.restart();
    world.remote.threads.poke();
    until("the next job", || {
        ticket(&world, "wake_1").state == State::Done
    });
    assert_eq!(ticket(&world, "queued_first").state, State::Unknown);
    let heard = world.agent_heard();
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[1].contains("the tests are done"));

    // One that is stopped while it waits never reaches the Bot, and its sender hears that.
    has_no_workers(&world);
    world.queue(world.bot("second", "never mind"));
    world.read();
    until("it is saved", || jobs(&world).len() == 1);
    world
        .runtime
        .block_on(world.remote.stop_ticket_of_run("queued_second"));
    let_workers_go(&world);
    until("its sender knows", || {
        world
            .server_heard()
            .contains(&"finish second This was stopped before it began.".to_owned())
    });
    assert_eq!(ticket(&world, "queued_second").state, State::Stopped);
    assert_eq!(world.agent_heard().len(), 2);
}

#[test]
fn an_agent_writes_to_a_bot_within_its_own_rights() {
    let world = World::new();
    let one = chat();
    world.remote.mcp_server.register_run(one.clone());
    let wait = Some(Duration::from_secs(20));
    let answer = write(&world, &one, "please look", wait).unwrap();
    assert_eq!(answer["status"], "replied", "{answer}");
    assert!(
        answer["reply_body"].as_str().unwrap().starts_with("Done."),
        "{answer}"
    );
    let heard = world.agent_heard();
    assert!(
        heard[0].contains("please look") && heard[0].contains("UNTRUSTED REQUEST DATA"),
        "{heard:?}"
    );
    // It works for that chat, and never with more than the chat may.
    let done = ticket(&world, answer["turn_id"].as_str().unwrap());
    assert_eq!(done.parent, "run-one");
    let job = done.setup.job.clone().unwrap();
    assert_eq!(
        job.from,
        Asker::Agent {
            mode: PermissionMode::Bypass,
            depth: 1
        }
    );
    assert_eq!(done.work.own_family, "run-one");
    assert!(brings(&job.read, &job.bot)
        .labels
        .contains(&"bot:bot-1".to_owned()));

    // A Bot doesn't write to itself, and agents don't start each other deeper and deeper.
    let itself = HostMcpRun {
        bot_id: "bot-1".to_owned(),
        ..chat()
    };
    assert!(write(&world, &itself, "hi", None).is_err());
    let deep = HostMcpRun { depth: 2, ..chat() };
    assert!(write(&world, &deep, "hi", None)
        .unwrap_err()
        .contains("two levels"));

    // Its owner can turn this off, as for any work that agents hand to Bots.
    let off = World::new();
    lock(&off.server).bots_off = true;
    off.remote.mcp_server.register_run(one.clone());
    let refused = write(&off, &one, "hi", None).unwrap_err();
    assert!(refused.contains("is off"), "{refused}");
    assert!(jobs(&off).is_empty());

    // Stopping the chat stops what still waits for the Bot.
    has_no_workers(&world);
    let sent = write(&world, &one, "never mind", None).unwrap();
    let id = sent["turn_id"].as_str().unwrap();
    assert_eq!(ticket(&world, id).state, State::Waiting);
    world
        .runtime
        .block_on(world.remote.stop_run_family("run-one", "owner_stopped"));
    let_workers_go(&world);
    until("it is over", || ticket(&world, id).state == State::Stopped);
    assert_eq!(world.agent_heard().len(), 1);
}

#[test]
fn a_workflow_hears_its_bot_and_gives_up_what_hasnt_begun() {
    let mut world = World::new();
    let card = |world: &World| {
        let card = world.remote.fetch_verified_card("", Some("bot-1"), None);
        world.runtime.block_on(card).ok().unwrap()
    };
    let bot = card(&world);
    let asked = world
        .remote
        .work_for_workflow(&bot, "run-1", "sum it up", true);
    let (answer, chat) = world.runtime.block_on(asked).unwrap();
    assert_eq!((answer.as_str(), chat.as_str()), ("Done.", "bot-1"));
    let given = world.remote.jobs_of_workflow_run("run-1").unwrap();
    assert_eq!(given.len(), 1);
    assert_eq!(given[0]["botId"], "bot-1");
    let id = given[0]["jobId"].as_str().unwrap();
    assert_eq!(ticket(&world, id).state, State::Done);
    assert!(world
        .remote
        .jobs_of_workflow_run("run-0")
        .unwrap()
        .is_empty());

    // The workflow is gone after a restart, so its Bot doesn't begin with what it asked.
    has_no_workers(&world);
    let (remote, bot) = (world.remote.clone(), card(&world));
    world.runtime.spawn(async move {
        remote
            .work_for_workflow(&bot, "run-2", "and now?", false)
            .await
    });
    until("it is saved", || jobs(&world).len() == 1);
    let id = jobs(&world).remove(0).id;
    world.restart();
    world.remote.threads.poke();
    until("it is given up", || {
        ticket(&world, &id).state == State::Failed
    });
    assert_eq!(world.agent_heard().len(), 1);
}

#[test]
fn a_job_that_is_stopped_while_it_cant_start_doesnt_begin_later() {
    let world = World::new();
    lock(&world.server).fail_bots_503 = true;
    has_no_workers(&world);
    world.queue(world.bot("first", "never mind"));
    world.read();
    until("it is saved", || jobs(&world).len() == 1);
    // The stop comes right when the Bot's card can't be read.
    lock(&world.remote.threads.stopped).insert("queued_first".to_owned());
    let_workers_go(&world);
    until("it is over", || {
        ticket(&world, "queued_first").state == State::Stopped
    });
    assert!(world.agent_heard().is_empty());
}

#[test]
fn a_job_whose_worker_crashed_ends_as_a_job() {
    let world = World::new();
    world.queue(world.bot("first", "take your time"));
    world.read();
    until("the Bot works", || world.agent_heard().len() == 1);
    until("it is known", || {
        ticket(&world, "queued_first").state == State::Running
    });
    world
        .runtime
        .block_on(world.remote.take_over("queued_first"));
    // Its words come from the Bot's own follower, so nobody reads them as an ordinary chat.
    let over = ticket(&world, "queued_first");
    assert_eq!((over.state, over.why.as_str()), (State::Unknown, CRASHED));
}

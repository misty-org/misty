use std::time::Instant;

use super::super::tests::agent_in;
use super::super::WORKERS;
use super::*;
use crate::host::remote::remote_control::queued::tests::World;

pub(in crate::host::threads) fn has_no_workers(world: &World) {
    let all = u32::try_from(WORKERS).unwrap();
    let workers = world.remote.threads.workers.clone();
    let all = world.runtime.block_on(workers.acquire_many_owned(all));
    std::mem::forget(all.unwrap());
}

fn ask(
    world: &World,
    exchange: &str,
    text: &str,
) -> tokio::task::JoinHandle<Result<Value, String>> {
    let card = world
        .runtime
        .block_on(world.remote.fetch_verified_card("", Some("bot-1"), None));
    let Ok(card) = card else {
        panic!("the Bot's card is fine")
    };
    let question = Question {
        exchange_id: exchange.to_owned(),
        card,
        text: text.to_owned(),
        allowed_tools: vec!["tasks.list".to_owned()],
    };
    let (remote, one) = (world.remote.clone(), agent_in("one"));
    remote.mcp_server.register_run(one.clone());
    world
        .runtime
        .spawn(async move { remote.ask_bot(&one, question).await })
}

fn questions(world: &World) -> Vec<Ticket> {
    let open = world.remote.threads.store().unwrap().open("owner", None);
    let mut open = open.unwrap();
    open.retain(|ticket| ticket.setup.question.is_some());
    open
}

pub(in crate::host::threads) fn until(what: &str, done: impl Fn() -> bool) {
    let began = Instant::now();
    while !done() {
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "never happened: {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn told(world: &World, exchange: &str) -> Option<Value> {
    let server = lock(&world.server);
    let told = server.exchange_patches.iter().rev();
    let mut told = told.filter(|(id, _)| id == exchange);
    told.next().map(|(_, told)| told.clone())
}

#[test]
fn a_question_is_saved_waits_survives_a_crash_and_is_held_by_stop() {
    let mut world = World::new();
    has_no_workers(&world);
    let asking = ask(&world, "ex-1", "What is the plan?");
    until("it is saved", || questions(&world).len() == 1);
    // It is in the queue, for whoever asked, and nothing was started for it yet.
    let saved = questions(&world).remove(0);
    assert_eq!(saved.state, State::Waiting);
    assert_eq!(saved.started_by, "question");
    assert_eq!(saved.parent, "run-one");
    assert!(world.agent_heard().is_empty());
    asking.abort();

    // After a restart nobody listens anymore, so the answer waits for the chat that asked.
    world.restart();
    world.remote.threads.poke();
    until("the answer", || told(&world, "ex-1").is_some());
    let answer = told(&world, "ex-1").unwrap();
    assert_eq!(answer["state"], "completed", "{answer}");
    assert_eq!(answer["response"], "Done.");
    assert_eq!(world.agent_heard().len(), 1, "{:?}", world.agent_heard());
    assert!(world.agent_heard()[0].contains("What is the plan?"));
    let over = world
        .remote
        .threads
        .store()
        .unwrap()
        .get(&saved.id)
        .unwrap()
        .unwrap();
    assert_eq!(over.state, State::Done);
    assert!(world.remote.wakes.has_waiting("one", "run-one"));
    // The copy of the agent's sign-in is gone with everything else of it.
    assert!(!job_scratch_dir(&world.remote.host_dir, "bot-1", &saved.id).exists());

    // One that is asked now is answered in the same call, and not a second time.
    let asking = ask(&world, "ex-2", "And now?");
    let answer = world.runtime.block_on(asking).unwrap().unwrap();
    assert_eq!(answer["answer"], "Done.");
    assert_eq!(answer["from"], "Test Bot");

    // Whoever asked is stopped, so the question never reaches the Bot.
    has_no_workers(&world);
    let asking = ask(&world, "ex-3", "never mind");
    until("it is saved", || questions(&world).len() == 1);
    world
        .runtime
        .block_on(world.remote.stop_run_family("run-one", "owner_stopped"));
    world.remote.threads.workers.add_permits(WORKERS);
    world.remote.threads.poke();
    let stopped = world.runtime.block_on(asking).unwrap();
    assert_eq!(stopped.unwrap_err(), "This was stopped.");
    until("the server knows", || told(&world, "ex-3").is_some());
    assert_eq!(told(&world, "ex-3").unwrap()["state"], "canceled");
    assert_eq!(world.agent_heard().len(), 2);
}

#[test]
fn stop_all_bots_ends_an_answer_on_its_way() {
    let world = World::new();
    let asking = ask(&world, "ex-1", "take your time");
    until("the Bot answers", || world.agent_heard().len() == 1);
    world
        .runtime
        .block_on(world.remote.stop_all_bots())
        .unwrap();
    let stopped = world.runtime.block_on(asking).unwrap();
    assert_eq!(stopped.unwrap_err(), "This was stopped.");
}

//! What keeps a Bot's job going on its computer, and what ends it.

use super::*;
use crate::host::bots::bot_jobs::MAX_OFFLINE_LEASE;

impl World {
    /// Starts a job that works for a few seconds, and answers its ID.
    fn long_job(&self) -> String {
        self.queue(self.bot("req_long", "Please take your time"));
        self.read();
        self.until("the job starts", |world| world.agent_heard().len() == 1);
        "queued_req_long".to_owned()
    }

    fn runs(&self, job_id: &str) -> bool {
        self.remote.active_jobs.get(job_id).is_some()
    }

    fn beats(&self) -> usize {
        lock(&self.server).job_beats
    }
}

#[test]
fn a_working_job_keeps_telling_the_server_after_its_message_is_gone() {
    let world = World::new();
    let job = world.long_job();
    world.until("the message is done with", |world| {
        lock(&world.server).messages.is_empty()
    });
    let before = world.beats();
    world.until("it says so again and again", |world| {
        world.beats() > before + 3
    });
    assert!(world.runs(&job));
    let active = world.remote.active_jobs.get(&job).unwrap();
    assert!(lock(&active).last_heartbeat_ok.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_job_the_server_gave_up_while_the_computer_slept_goes_on() {
    let world = World::new();
    let job = world.long_job();
    {
        let mut server = lock(&world.server);
        server.comes_back = true;
        server.job_beat_answer = Some(404);
    }
    world.until("the server takes it up again", |world| {
        lock(&world.server).job_beat_answer.is_none()
    });
    let before = world.beats();
    world.until("it goes on", |world| world.beats() > before + 3);
    assert!(world.runs(&job));
    let passes: Vec<String> = world
        .remote
        .mcp_server
        .active_runs()
        .into_iter()
        .map(|run| run.run_pass_token)
        .collect();
    assert_eq!(passes, ["mrp_again"]);
}

#[test]
fn a_job_that_ended_on_the_server_ends_here_too() {
    let world = World::new();
    let job = world.long_job();
    assert_eq!(world.remote.mcp_server.active_runs().len(), 1);
    lock(&world.server).job_beat_answer = Some(404);
    // Its tools go first, so nothing it still tries goes through while its agent stops.
    let began = Instant::now();
    world.until("its tools are gone", |world| {
        world.remote.mcp_server.active_runs().is_empty()
    });
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "it kept its tools"
    );
    world.until("it ends", |world| !world.runs(&job));
}

#[test]
fn a_job_stops_itself_only_after_the_server_was_gone_for_long() {
    let world = World::new();
    let job = world.long_job();
    lock(&world.server).job_beat_answer = Some(503);
    let before = world.beats();
    world.until("it asks in vain", |world| world.beats() > before + 3);
    assert!(world.runs(&job), "a short outage must not end a job");
    let Some(long_ago) = Instant::now().checked_sub(MAX_OFFLINE_LEASE) else {
        return;
    };
    let active = world.remote.active_jobs.get(&job).unwrap();
    lock(&active).last_heartbeat_ok = long_ago;
    drop(active);
    world.until("it ends", |world| !world.runs(&job));
}

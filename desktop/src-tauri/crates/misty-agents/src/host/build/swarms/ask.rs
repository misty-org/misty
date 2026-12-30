//! What a window or the owner's phone asks about swarms. Both are the owner, and both ask the same things.

use std::sync::Arc;

use serde_json::{json, Value};

use super::store::{self, PartState, Question, SwarmState, TurnState, COORDINATOR};
use super::{now, run, setup, short, show, talk, text, Caller, RemoteControl};
use crate::host::runs::wakes::WakeSources;

pub(super) async fn answer(
    control: &Arc<RemoteControl>,
    asked: Value,
    caller: Caller,
) -> Result<Value, String> {
    let account = control.account_id();
    let account = account.as_str();
    let ask = text(&asked, "ask")?;
    match ask {
        "list" => return show::list(control, account, &asked),
        "templates" => return show::templates(control, account, &asked),
        "save_template" => return setup::save_template(control, account, &asked),
        "remove_template" | "restore_template" => {
            setup::remove_template(
                control,
                account,
                text(&asked, "id")?,
                ask == "remove_template",
            )?;
            return Ok(json!({ "ok": true }));
        }
        "start" => return setup::start(control, account, &asked, &caller).await,
        "of" => {
            // Which swarm a chat belongs to, for its header.
            let place = control.build.swarms.place_of(text(&asked, "conversation")?);
            return Ok(place.map_or(
                json!({ "swarm": null, "part": null }),
                |(swarm, part)| json!({ "swarm": swarm, "part": part }),
            ));
        }
        _ => {}
    }
    let id = text(&asked, "swarm")?;
    match ask {
        "state" => return show::state(control, account, id),
        "texts" => return show::texts(control, account, id),
        "part" => return show::part(control, account, id, text(&asked, "part")?),
        "asks" => return show::asks(control, account, id, &asked),
        "notes" => return show::notes(control, account, id, &asked),
        "result" => return show::result(control, account, id),
        "add_chat" => return setup::add_chat(control, account, id, &asked).await,
        "set_note" => return setup::set_note(control, account, id, &asked),
        "remove_note" => {
            store::change(control, |db| {
                store::drop_note(db, account, id, text(&asked, "name")?)
            })?;
            control.tell_swarm_changed(id);
        }
        "set" => setup::set(control, account, id, &asked)?,
        "pause" => pause(control, account, id)?,
        "resume" => run::go_on(control, account, id)?,
        "stop" => run::stop_swarm(control, account, id).await?,
        "stop_part" => {
            let part = text(&asked, "part")?;
            run::stop_part(control, account, id, part, "You stopped it.").await?;
            tell_coordinator(control, account, id, part, "stopped")?;
        }
        "start_part" => {
            start_part(
                control,
                account,
                id,
                text(&asked, "part")?,
                asked["words"].as_str(),
            )?;
        }
        "remove_part" => setup::let_chat_go(control, account, id, text(&asked, "part")?)?,
        "apart" => setup::take_apart(control, account, id)?,
        "together" => setup::bring_together(control, account, id)?,
        "arrange" => setup::arrange(control, account, id, &asked)?,
        "decide" => {
            decide(
                control,
                account,
                id,
                text(&asked, "id")?,
                text(&asked, "answer")?,
            )
            .await?;
        }
        "approve" => {
            approve(control, account, id, &asked, &caller).await?;
        }
        _ => return Err("This version of Misty doesn't know that.".into()),
    }
    Ok(json!({ "ok": true }))
}

/// Nothing new starts. What works goes on to the end of its turn.
fn pause(control: &Arc<RemoteControl>, account: &str, id: &str) -> Result<(), String> {
    store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        if swarm.state != SwarmState::Running {
            return Err("This swarm isn't running.".into());
        }
        swarm.state = SwarmState::Paused;
        swarm.why = "You paused it.".into();
        store::save_swarm(db, account, &swarm)
    })?;
    control.build.swarms.poke();
    control.tell_swarm_changed(id);
    Ok(())
}

fn tell_coordinator(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    part_id: &str,
    what: &str,
) -> Result<(), String> {
    store::change(control, |db| {
        let part = store::part(db, account, id, part_id)?;
        run::write_to(
            db,
            account,
            id,
            COORDINATOR,
            "news",
            "Misty",
            format!("The owner {what} \"{}\" ({part_id}).", part.title),
            WakeSources::default(),
        )
    })?;
    control.build.swarms.poke();
    Ok(())
}

fn start_part(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    part_id: &str,
    words: Option<&str>,
) -> Result<(), String> {
    store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        if matches!(swarm.state, SwarmState::Stopped | SwarmState::Finished) {
            return Err("This swarm is over. Let it go on first.".into());
        }
        let mut part = store::part(db, account, id, part_id)?;
        if !part.state.over() && part.state != PartState::Held {
            return Err("This chat is already in line or working.".into());
        }
        part.stuck = 0;
        let waits = store::open_turns(db, account, id)?
            .into_iter()
            .find(|turn| turn.part == part_id && turn.state == TurnState::ToGive);
        if let Some(mut turn) = waits {
            // It waits for a limit or a connection. The owner says that is over, so the same turn goes out now.
            swarm.holds.remove(&part.engine);
            store::save_swarm(db, account, &swarm)?;
            turn.not_before = 0;
            store::save_turn(db, account, &turn)?;
            part.state = PartState::Queued;
            part.why.clear();
            part.retry_at = 0;
            store::save_part(db, account, id, &part)?;
            return close_stuck(db, account, id, part_id);
        }
        let why = match words.map(str::trim).filter(|words| !words.is_empty()) {
            Some(words) => format!(
                "The owner starts you again and says: {}",
                short(words, 4_000)
            ),
            None => "The owner starts you again.".to_owned(),
        };
        run::start_part_again(db, account, id, &mut part, &why)?;
        close_stuck(db, account, id, part_id)
    })?;
    tell_coordinator(control, account, id, part_id, "started again")?;
    control.tell_swarm_changed(id);
    Ok(())
}

/// What Misty asked about a part that stopped is answered when the owner starts it another way.
fn close_stuck(
    db: &rusqlite::Connection,
    account: &str,
    id: &str,
    part: &str,
) -> Result<(), String> {
    for mut question in store::open_questions(db, account, id)? {
        if question.kind == "stuck" && question.part == part {
            question.state = "answered".into();
            question.answered_by = "owner".into();
            question.answered_at = Some(now());
            store::save_question(db, account, &question)?;
        }
    }
    Ok(())
}

/// The owner's answer to something on their list.
async fn decide(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    question_id: &str,
    words: &str,
) -> Result<(), String> {
    let words = short(words, 6_000);
    let question = store::change(control, |db| {
        let mut question = store::question(db, account, id, question_id)?
            .ok_or("That question isn't there any more.")?;
        if !question.is_open() {
            return Err("That was already answered.".into());
        }
        question.state = "answered".into();
        question.answer.clone_from(&words);
        question.answered_by = "owner".into();
        question.answered_at = Some(now());
        store::save_question(db, account, &question)?;
        if question.kind == "question" {
            // The owner's own words, and the only place in a swarm where they come from.
            run::write_to(
                db,
                account,
                id,
                &question.part,
                "answer",
                "the owner",
                format!("You asked: {}\n{words}", short(&question.text, 600)),
                question.sources.clone(),
            )?;
        }
        Ok(question)
    })?;
    if question.kind == "stuck" {
        after_stuck(control, account, id, &question, &words).await?;
    }
    control.build.swarms.poke();
    control.tell_swarm_changed(id);
    Ok(())
}

async fn after_stuck(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    question: &Question,
    words: &str,
) -> Result<(), String> {
    if question.part == COORDINATOR {
        return store::change(control, |db| {
            let mut swarm = store::swarm(db, account, id)?;
            swarm.coordinator_rests = false;
            swarm.coordinator_failures = 0;
            swarm.told_idle = false;
            store::save_swarm(db, account, &swarm)?;
            if words == run::START_AGAIN {
                return Ok(());
            }
            run::write_to(
                db,
                account,
                id,
                COORDINATOR,
                "answer",
                "the owner",
                words.to_owned(),
                WakeSources::default(),
            )
        });
    }
    let about_messages = question.options.iter().any(|option| option == talk::GO_ON);
    if words == run::LEAVE_OUT {
        run::stop_part(control, account, id, &question.part, "You left it out.").await?;
        return tell_coordinator(control, account, id, &question.part, "left out");
    }
    if about_messages {
        return store::change(control, |db| {
            store::forget_rounds(db, account, id, COORDINATOR, &question.part)?;
            let mut said = "The owner lets you write to each other again.".to_owned();
            if words != talk::GO_ON {
                said = format!("{said} They say: {words}");
            }
            for to in [COORDINATOR, question.part.as_str()] {
                run::write_to(
                    db,
                    account,
                    id,
                    to,
                    "news",
                    "the owner",
                    said.clone(),
                    WakeSources::default(),
                )?;
            }
            Ok(())
        });
    }
    let words = (words != run::START_AGAIN).then_some(words);
    start_part(control, account, id, &question.part, words)
}

/// Answers what an agent of the swarm asks permission for, the way the chat itself does.
async fn approve(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    asked: &Value,
    caller: &Caller,
) -> Result<(), String> {
    let request = text(asked, "id")?;
    let conversation = text(asked, "conversation")?;
    let belongs = {
        let db = store::open(control)?;
        store::swarm(&db, account, id)?.coordinator == conversation
            || store::parts(&db, account, id)?
                .iter()
                .any(|part| part.conversation == conversation)
    };
    if !belongs {
        return Err("That chat isn't in this swarm.".into());
    }
    let ask = control
        .build
        .swarms
        .heard
        .asks_of(conversation)
        .into_iter()
        .find(|ask| ask.request == request)
        .ok_or("That was already answered.")?;
    let sender = control.owner_actor_id(match caller {
        Caller::App => "app",
        Caller::Device(device) => device,
    });
    let answering = control
        .answer_remote_turn(&ask.session, ask.request.clone(), &asked["answer"], sender)
        .map_err(|(_, why)| why)?;
    if let Err(why) = answering.await {
        control.clear_answered_ask(&ask.session, &ask.request);
        return Err(why.to_string());
    }
    control.tell_swarm_changed(id);
    Ok(())
}

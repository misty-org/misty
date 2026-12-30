//! The tools the chats of a swarm have. Which chat calls decides what it may do: only the coordinator plans, decides and
//! ends the swarm. What a chat says to another one is somebody else's text there, and carries on what it had read.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use misty_core::protocol::NotificationSeverity;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::store::{
    self, CheckResult, Mail, Note, Part, PartState, Question, Report, Swarm, SwarmState,
    COORDINATOR,
};
use super::{
    join, learn_members, now, run, short, show, text, RemoteControl, ToolCall, MOST_PARTS,
    MOST_ROUNDS,
};
use crate::engine::EngineKind;
use crate::host::remote::remote_control::random_id;
use crate::host::runs::wakes::WakeSources;
use crate::tools::ChatWorkAction as Work;

const MOST_NOTES: usize = 40;
const MOST_NOTE: usize = 2_000;
const MOST_MESSAGE: usize = 6_000;
const MOST_CHECKS: usize = 8;
pub(super) const GO_ON: &str = "Let them go on";

struct Asker<'a> {
    control: &'a Arc<RemoteControl>,
    call: &'a ToolCall<'a>,
    account: String,
    swarm: String,
    /// Its part, or `COORDINATOR`.
    part: String,
}

impl Asker<'_> {
    fn coordinates(&self) -> Result<(), String> {
        if self.part == COORDINATOR {
            Ok(())
        } else {
            Err("Only the coordinator does that. Ask it with swarm_ask.".into())
        }
    }

    fn change<T>(&self, work: impl FnOnce(&Connection) -> Result<T, String>) -> Result<T, String> {
        let done = store::change(self.control, work)?;
        self.control.build.swarms.poke();
        self.control.tell_swarm_changed(&self.swarm);
        Ok(done)
    }

    /// The ID the caller made up, so that a repeated call isn't done twice.
    fn request(&self, what: &str) -> String {
        match self.call.args["requestId"].as_str().map(str::trim) {
            Some(id) if !id.is_empty() => format!("{what}:{}:{id}", self.part),
            _ => random_id(&format!("{what}:")),
        }
    }
}

pub(super) async fn tool(
    control: &Arc<RemoteControl>,
    work: Work,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    let Some((swarm, part)) = control.build.swarms.place_of(call.conversation) else {
        return Err(
            "This chat has no swarm. Its owner starts one with \"Start a swarm\" in the chat's menu.".into(),
        );
    };
    let asker = Asker {
        control,
        call,
        account: control.account_id(),
        swarm,
        part,
    };
    match work {
        Work::SwarmRead => show::for_agent(control, &asker.account, &asker.swarm, &asker.part),
        Work::SwarmPlan => plan(&asker),
        Work::SwarmNote => note(&asker),
        Work::SwarmMessage => message(&asker),
        Work::SwarmAnswer => answer(&asker),
        Work::SwarmReport => report(&asker).await,
        Work::SwarmAsk => ask(&asker),
        Work::SwarmStop => stop(&asker).await,
        Work::SwarmIntegrate => integrate(&asker).await,
        Work::SwarmFinish => finish(&asker).await,
        _ => Err("This version of Misty doesn't know that.".into()),
    }
}

fn goes_on(swarm: &Swarm) -> Result<(), String> {
    match swarm.state {
        SwarmState::Running | SwarmState::Paused => Ok(()),
        SwarmState::Stopped => {
            Err("The owner stopped this swarm. Only they can start it again.".into())
        }
        SwarmState::Finished | SwarmState::Apart => Err("This swarm is finished.".into()),
    }
}

fn list_of(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect()
}

/// `notChecked` is a list for some agents and a sentence for others.
fn words_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim().to_owned(),
        _ => list_of(value).join("; "),
    }
}

/// A part's ID is also the end of its branch and the name of a folder, so only plain ones are taken.
pub(super) fn is_part_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id != COORDINATOR
        && id != "result"
        && id != "owner"
}

fn file_pattern(raw: &str) -> Result<String, String> {
    let path = raw.trim().trim_start_matches("./").replace('\\', "/");
    let fine = !path.is_empty()
        && path.len() <= 200
        && !path.starts_with('/')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && !path.split('/').any(|step| step == "..");
    if fine {
        Ok(path)
    } else {
        Err(format!(
            "\"{}\" isn't a path in the repository, such as src/api/.",
            short(raw, 80)
        ))
    }
}

/// The agent a part gets. What the owner chose for the swarm is the owner's to change.
fn agent_of(swarm: &Swarm, own: (&str, &str), item: &Value) -> Result<(String, String), String> {
    let asked = item["agent"].as_str().map(str::trim).unwrap_or_default();
    let model = item["model"].as_str().map(str::trim).unwrap_or_default();
    let chosen = swarm.setup.engine.as_str();
    if !chosen.is_empty() {
        if !asked.is_empty() && asked != chosen {
            return Err(format!(
                "The owner chose {chosen} for every chat of this swarm."
            ));
        }
        let chosen_model = swarm.setup.model.as_str();
        if !chosen_model.is_empty() && !model.is_empty() && model != chosen_model {
            return Err(format!(
                "The owner chose the model {chosen_model} for every chat of this swarm."
            ));
        }
        let model = if chosen_model.is_empty() {
            model
        } else {
            chosen_model
        };
        return Ok((chosen.to_owned(), model.to_owned()));
    }
    let engine = if asked.is_empty() { own.0 } else { asked };
    if !EngineKind::ALL.iter().any(|kind| kind.id() == engine) {
        return Err(format!(
            "\"{}\" isn't an agent. agents_list shows the ones there are.",
            short(engine, 60)
        ));
    }
    let model = if model.is_empty() && engine == own.0 {
        own.1
    } else {
        model
    };
    Ok((engine.to_owned(), model.to_owned()))
}

/// Every part that has to be done before this one, also through others.
fn before_it(parts: &BTreeMap<String, Part>, id: &str) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    let mut next = vec![id.to_owned()];
    while let Some(id) = next.pop() {
        for on in parts.get(&id).into_iter().flat_map(|part| &part.depends_on) {
            if all.insert(on.clone()) {
                next.push(on.clone());
            }
        }
    }
    all
}

/// Checks a whole plan: every part exists, nothing waits for itself, and no two parts own the same files at one time.
pub(super) fn check_plan(parts: &BTreeMap<String, Part>) -> Result<(), String> {
    if parts.len() > MOST_PARTS {
        return Err(format!("A swarm can have {MOST_PARTS} parts at most."));
    }
    let mut before = BTreeMap::new();
    for (id, part) in parts {
        if let Some(unknown) = part.depends_on.iter().find(|on| !parts.contains_key(*on)) {
            return Err(format!(
                "\"{id}\" waits for \"{unknown}\", and there is no such part."
            ));
        }
        let waits_for = before_it(parts, id);
        if waits_for.contains(id) {
            return Err(format!(
                "\"{id}\" would wait for itself. Change what it depends on."
            ));
        }
        before.insert(id, waits_for);
    }
    let open = |part: &Part| !part.is_in() && part.state != PartState::Stopped;
    let all: Vec<(&String, &Part)> = parts.iter().filter(|(_, part)| open(part)).collect();
    for (at, (id, part)) in all.iter().enumerate() {
        for (other_id, other) in &all[at + 1..] {
            if before[*id].contains(*other_id) || before[*other_id].contains(*id) {
                continue;
            }
            let both = part
                .files
                .iter()
                .find(|file| other.files.iter().any(|others| join::overlap(file, others)));
            if let Some(both) = both {
                return Err(format!(
                    "\"{id}\" and \"{other_id}\" would both change {both} at the same time. Let one depend on the \
                     other, or give the file to one of them."
                ));
            }
        }
    }
    Ok(())
}

/// A part of the plan that has no chat yet. The chat's ID is made now, so everything can name it.
pub(super) fn new_part(swarm: &Swarm, id: &str, title: &str, work: &str, position: i64) -> Part {
    let branch = swarm
        .branch
        .strip_suffix("result")
        .map(|start| format!("{start}{id}"))
        .unwrap_or_default();
    Part {
        id: id.to_owned(),
        title: short(title, 100),
        work: work.to_owned(),
        conversation: format!("bthr_{}", &random_id("")[..16]),
        branch,
        created_at: now(),
        position,
        ..Part::default()
    }
}

fn plan(asker: &Asker<'_>) -> Result<Value, String> {
    asker.coordinates()?;
    let items = asker.call.args["parts"]
        .as_array()
        .filter(|items| !items.is_empty())
        .ok_or("Missing parts.")?;
    let own = asker
        .control
        .wakes
        .load_chat_wake_context(asker.call.conversation)?
        .map(|own| (own.engine, own.model))
        .unwrap_or_default();
    let answer = asker.change(|db| {
        let account = &asker.account;
        let mut swarm = store::swarm(db, account, &asker.swarm)?;
        if swarm.state != SwarmState::Finished {
            goes_on(&swarm)?;
        }
        let mut parts: BTreeMap<String, Part> = store::parts(db, account, &swarm.id)?
            .into_iter()
            .map(|part| (part.id.clone(), part))
            .collect();
        let mut position = parts.values().map(|part| part.position).max().unwrap_or(0);
        let (mut changed, mut dropped, mut new_work) = (Vec::new(), Vec::new(), HashSet::new());
        for item in items {
            let id = text(item, "id")?;
            if item["drop"] == json!(true) {
                let part = parts.get(id).ok_or_else(|| format!("There is no part \"{id}\"."))?;
                if part.started || part.joined_chat || part.state == PartState::Preparing {
                    return Err(format!(
                        "\"{id}\" has already started. Stop it with swarm_stop instead."
                    ));
                }
                parts.remove(id);
                dropped.push(id.to_owned());
                continue;
            }
            if !is_part_id(id) {
                return Err(format!(
                    "\"{}\" can't be the ID of a part. Use small letters, numbers and hyphens, such as phone-ui.",
                    short(id, 60)
                ));
            }
            let is_new = !parts.contains_key(id);
            let mut part = match parts.get(id) {
                Some(part) => part.clone(),
                None => {
                    position += 1;
                    let title = text(item, "title").map_err(|_| format!("\"{id}\" needs a title."))?;
                    let work = text(item, "work").map_err(|_| format!("\"{id}\" needs its work."))?;
                    new_part(&swarm, id, title, work, position)
                }
            };
            if let Some(title) = item["title"].as_str().map(str::trim).filter(|title| !title.is_empty()) {
                part.title = short(title, 100);
            }
            if let Some(work) = item["work"].as_str().map(str::trim).filter(|work| !work.is_empty()) {
                if work.len() > 20_000 {
                    return Err(format!(
                        "The work of \"{id}\" is too long. Put the details in a file and name it."
                    ));
                }
                if !is_new && part.work != work {
                    new_work.insert(id.to_owned());
                }
                part.work = work.to_owned();
            }
            if item["dependsOn"].is_array() {
                part.depends_on = list_of(&item["dependsOn"]);
            }
            if item["files"].is_array() {
                let files = list_of(&item["files"]);
                if files.len() > 40 {
                    return Err(format!("Name 40 files or folders for \"{id}\" at most."));
                }
                part.files = files
                    .iter()
                    .map(|file| file_pattern(file))
                    .collect::<Result<_, _>>()?;
            }
            let wants_agent = item["agent"].is_string() || item["model"].is_string();
            if part.started || part.joined_chat {
                if wants_agent {
                    return Err(format!("\"{id}\" already works, so its agent stays."));
                }
            } else if is_new || wants_agent {
                (part.engine, part.model) = agent_of(&swarm, (own.0.as_str(), own.1.as_str()), item)?;
            }
            part.sources.merge(&asker.call.sources);
            parts.insert(id.to_owned(), part);
            if !changed.contains(&id.to_owned()) {
                changed.push(id.to_owned());
            }
        }
        check_plan(&parts)?;
        for id in &dropped {
            store::drop_part(db, account, &swarm.id, id)?;
        }
        for id in &changed {
            let part = parts.get_mut(id).ok_or("That part is gone.")?;
            if part.state == PartState::Queued && !part.started {
                // It may have to wait for more now.
                part.state = PartState::Waiting;
            }
            if new_work.contains(id) && (part.started || part.joined_chat) {
                part.with_swarm = false;
                run::start_part_again(
                    db,
                    account,
                    &swarm.id,
                    part,
                    "The coordinator changed your work.",
                )?;
            } else {
                store::save_part(db, account, &swarm.id, part)?;
            }
        }
        swarm.state = if swarm.state == SwarmState::Finished {
            SwarmState::Running
        } else {
            swarm.state
        };
        swarm.ended_at = None;
        swarm.told_idle = false;
        store::save_swarm(db, account, &swarm)?;
        Ok(json!({
            "parts": parts.values().map(|part| json!({
                "id": part.id, "state": part.state.word(), "dependsOn": part.depends_on,
            })).collect::<Vec<_>>(),
            "atOnce": swarm.setup.max_running,
            "next": "The parts start by themselves. End your answer now. Misty gives you a new turn when a chat \
                     reports, asks something, or needs you.",
        }))
    })?;
    learn_members(asker.control)?;
    Ok(answer)
}

fn note(asker: &Asker<'_>) -> Result<Value, String> {
    asker.coordinates()?;
    let args = &asker.call.args;
    let name = text(args, "key")?;
    if name.len() > 60 {
        return Err("Give the note a shorter key.".into());
    }
    let words = args["text"].as_str().unwrap_or_default().trim();
    if words.len() > MOST_NOTE {
        return Err(format!(
            "Keep a note under {MOST_NOTE} characters. Every chat of the swarm reads it."
        ));
    }
    asker.change(|db| {
        let account = &asker.account;
        goes_on(&store::swarm(db, account, &asker.swarm)?)?;
        let notes = store::notes(db, account, &asker.swarm)?;
        if let Some(there) = notes.iter().find(|note| note.name == name) {
            if there.by == "owner" {
                return Err("The owner wrote that one, so only they change it. Use another key.".into());
            }
        } else if notes.len() >= MOST_NOTES {
            return Err(format!("There are {MOST_NOTES} notes already. Take one away first."));
        }
        if words.is_empty() {
            store::drop_note(db, account, &asker.swarm, name)?;
            return Ok(json!({ "ok": true }));
        }
        let kind = if args["noteKind"] == json!("rule") { "rule" } else { "note" };
        store::save_note(
            db,
            account,
            &asker.swarm,
            &Note {
                name: name.to_owned(),
                kind: kind.to_owned(),
                text: words.to_owned(),
                by: "coordinator".into(),
                sources: asker.call.sources.clone(),
                updated_at: now(),
            },
        )?;
        Ok(json!({
            "ok": true,
            "next": "Every chat gets it with its next turn. Write to one with swarm_message if it has to know now.",
        }))
    })
}

fn title_of(db: &Connection, account: &str, swarm: &str, part: &str) -> Result<String, String> {
    if part == COORDINATOR {
        Ok("the coordinator".into())
    } else {
        Ok(store::part(db, account, swarm, part)?.title)
    }
}

/// Whether two chats have written to each other as often as they may. The first time somebody else is asked to decide.
/// What this writes down has to stay, so it never ends the change with an error.
fn too_many_rounds(
    db: &Connection,
    asker: &Asker<'_>,
    swarm: &Swarm,
    other: &str,
) -> Result<(bool, Vec<run::Notice>), String> {
    let account = &asker.account;
    let before = store::count_round(db, account, &swarm.id, &asker.part, other)?;
    if before < MOST_ROUNDS {
        return Ok((false, Vec::new()));
    }
    let mut notices = Vec::new();
    if before == MOST_ROUNDS {
        let a = title_of(db, account, &swarm.id, &asker.part)?;
        let b = title_of(db, account, &swarm.id, other)?;
        if asker.part == COORDINATOR || other == COORDINATOR {
            let part = if asker.part == COORDINATOR {
                other
            } else {
                &asker.part
            };
            notices.push(run::ask_owner(
                db,
                account,
                swarm,
                part,
                &format!(
                    "\"{a}\" and \"{b}\" wrote to each other {MOST_ROUNDS} times without an end. Can they go on?"
                ),
                &[GO_ON, run::LEAVE_OUT],
            )?);
        } else {
            run::write_to(
                db,
                account,
                &swarm.id,
                COORDINATOR,
                "news",
                "Misty",
                format!(
                    "\"{a}\" ({}) and \"{b}\" ({other}) wrote to each other {MOST_ROUNDS} times. They can't write to \
                     each other any more. Decide for them, and tell each with swarm_message.",
                    asker.part
                ),
                WakeSources::default(),
            )?;
        }
    }
    Ok((true, notices))
}

fn message(asker: &Asker<'_>) -> Result<Value, String> {
    let args = &asker.call.args;
    let to = text(args, "partId")?;
    let body = text(args, "body")?;
    if body.len() > MOST_MESSAGE {
        return Err(
            "That is too long for a message. Put the details in a file and name it.".into(),
        );
    }
    if to == asker.part {
        return Err("That is this chat itself.".into());
    }
    let request = asker.request("message");
    let (sent, notices) = asker.change(|db| {
        let account = &asker.account;
        let swarm = store::swarm(db, account, &asker.swarm)?;
        goes_on(&swarm)?;
        if to != COORDINATOR {
            let part = store::part(db, account, &swarm.id, to)?;
            if matches!(part.state, PartState::Stopped | PartState::Failed) {
                return Err(format!(
                    "\"{}\" was stopped, so it can't answer.",
                    part.title
                ));
            }
        }
        if store::was_sent(db, account, &swarm.id, &request)? {
            return Ok((true, Vec::new()));
        }
        let (too_many, notices) = too_many_rounds(db, asker, &swarm, to)?;
        if too_many {
            return Ok((false, notices));
        }
        let from = title_of(db, account, &swarm.id, &asker.part)?;
        let sources = if asker.part == COORDINATOR {
            asker.call.sources.clone()
        } else {
            run::outside(&from, &asker.call.sources)
        };
        store::send(
            db,
            account,
            &swarm.id,
            to,
            &request,
            &Mail {
                kind: "message".into(),
                from,
                text: body.to_owned(),
                sources,
                at: now(),
                ..Mail::default()
            },
        )?;
        Ok((true, notices))
    })?;
    run::notify(asker.control, notices);
    if !sent {
        return Err(format!(
            "You wrote to each other {MOST_ROUNDS} times. {}",
            if asker.part == COORDINATOR || to == COORDINATOR {
                "The owner decides now whether you go on. Do what you can without it."
            } else {
                "The coordinator decides now. Do what you can without it."
            }
        ));
    }
    Ok(json!({
        "ok": true,
        "next": "It reads this in its next turn. If you need its answer to go on, end your answer now.",
    }))
}

fn answer(asker: &Asker<'_>) -> Result<Value, String> {
    asker.coordinates()?;
    let args = &asker.call.args;
    let id = text(args, "questionId")?;
    let words = args["answer"].as_str().unwrap_or_default().trim();
    let to_owner = args["askOwner"] == json!(true);
    if words.is_empty() && !to_owner {
        return Err("Give an answer, or set askOwner when the owner has to decide.".into());
    }
    if words.len() > MOST_MESSAGE {
        return Err("That answer is too long. Put the details in a file and name it.".into());
    }
    let notice = asker.change(|db| {
        let account = &asker.account;
        let swarm = store::swarm(db, account, &asker.swarm)?;
        goes_on(&swarm)?;
        let mut question = store::question(db, account, &swarm.id, id)?
            .ok_or_else(|| format!("There is no question {id}."))?;
        match question.state.as_str() {
            "coordinator" => {}
            "owner" => return Err("The owner decides that one.".into()),
            _ => return Err("That question was already answered.".into()),
        }
        if !to_owner {
            question.state = "answered".into();
            question.answer = words.to_owned();
            question.answered_by = "coordinator".into();
            question.answered_at = Some(now());
            store::save_question(db, account, &question)?;
            run::write_to(
                db,
                account,
                &swarm.id,
                &question.part,
                "answer",
                "the coordinator",
                format!("You asked: {}\n{words}", short(&question.text, 600)),
                asker.call.sources.clone(),
            )?;
            return Ok(None);
        }
        question.state = "owner".into();
        question.owner_since = Some(now());
        question.sources.merge(&asker.call.sources);
        if !words.is_empty() {
            question.text = format!("{}\n\nThe coordinator says: {words}", question.text);
        }
        store::save_question(db, account, &question)?;
        let mut part = store::part(db, account, &swarm.id, &question.part)?;
        if part.state == PartState::Asking {
            part.why = "Waits for your decision.".into();
            store::save_part(db, account, &swarm.id, &part)?;
        }
        Ok(Some(needs_decision(&swarm, &question.text)))
    })?;
    run::notify(asker.control, notice.into_iter().collect());
    Ok(json!({ "ok": true }))
}

fn needs_decision(swarm: &Swarm, body: &str) -> run::Notice {
    run::Notice {
        title: format!("{} needs a decision", short(&swarm.title, 60)),
        body: short(body, 300),
        severity: NotificationSeverity::NeedsAction,
    }
}

async fn report(asker: &Asker<'_>) -> Result<Value, String> {
    if asker.part == COORDINATOR {
        return Err("The coordinator ends the swarm with swarm_finish.".into());
    }
    let args = &asker.call.args;
    let outcome = text(args, "outcome")?;
    if outcome != "done" && outcome != "blocked" {
        return Err("The outcome is done or blocked.".into());
    }
    let summary = short(text(args, "summary")?, 6_000);
    let not_checked = short(&words_of(&args["notChecked"]), 1_500);
    let part = {
        let db = store::open(asker.control)?;
        goes_on(&store::swarm(&db, &asker.account, &asker.swarm)?)?;
        store::part(&db, &asker.account, &asker.swarm, &asker.part)?
    };
    let mut head = String::new();
    if outcome == "done" && !part.branch.is_empty() {
        let without_git = asker.control.build.machines.has(&part.conversation);
        let it = part.clone();
        head = join::blocking(move || {
            if without_git {
                join::commit_rest(&it)?;
            }
            join::head_of(&it)
        })
        .await?;
    }
    asker.change(|db| {
        let mut part = store::part(db, &asker.account, &asker.swarm, &asker.part)?;
        if part.state == PartState::Stopped {
            return Err("This part was stopped, so its report isn't needed any more.".into());
        }
        if !head.is_empty() {
            part.head = head;
        }
        part.sources.merge(&asker.call.sources);
        part.reported = Some(Report {
            outcome: outcome.to_owned(),
            summary,
            not_checked,
            at: now(),
        });
        store::save_part(db, &asker.account, &asker.swarm, &part)
    })?;
    Ok(
        json!({ "ok": true, "next": "End your answer now. The coordinator gets your report when this turn is over." }),
    )
}

fn ask(asker: &Asker<'_>) -> Result<Value, String> {
    let args = &asker.call.args;
    let words = text(args, "question")?;
    if words.len() > MOST_MESSAGE {
        return Err(
            "That is too long for a question. Put the details in a file and name it.".into(),
        );
    }
    let options: Vec<String> = list_of(&args["options"])
        .into_iter()
        .take(6)
        .map(|option| short(&option, 200))
        .collect();
    let request = asker.request("ask");
    let (id, notices, for_owner) = asker.change(|db| {
        let account = &asker.account;
        let swarm = store::swarm(db, account, &asker.swarm)?;
        goes_on(&swarm)?;
        let there = store::open_questions(db, account, &swarm.id)?
            .into_iter()
            .find(|question| question.part == asker.part && question.text == words);
        if let Some(there) = there {
            return Ok((there.id, Vec::new(), there.state == "owner"));
        }
        let mut notices = Vec::new();
        let mut for_owner = asker.part == COORDINATOR;
        if !for_owner {
            // Asking counts as writing to the coordinator, so the two can't go on like that without an end either.
            let (too_many, more) = too_many_rounds(db, asker, &swarm, COORDINATOR)?;
            for_owner = too_many;
            notices.extend(more);
        }
        let from = title_of(db, account, &swarm.id, &asker.part)?;
        let sources = if asker.part == COORDINATOR {
            asker.call.sources.clone()
        } else {
            run::outside(&from, &asker.call.sources)
        };
        let question = Question {
            id: random_id("ask_"),
            swarm: swarm.id.clone(),
            part: asker.part.clone(),
            kind: "question".into(),
            text: words.to_owned(),
            options: options.clone(),
            state: if for_owner { "owner" } else { "coordinator" }.into(),
            created_at: now(),
            owner_since: for_owner.then(now),
            sources: sources.clone(),
            ..Question::default()
        };
        if for_owner {
            notices.push(needs_decision(&swarm, words));
        } else {
            let choices = if options.is_empty() {
                String::new()
            } else {
                format!("\nIt could go on with: {}", options.join(" / "))
            };
            let first = store::send(
                db,
                account,
                &swarm.id,
                COORDINATOR,
                &request,
                &Mail {
                    kind: "question".into(),
                    from: format!("\"{from}\" ({})", asker.part),
                    text: format!(
                        "{words}{choices}\nAnswer with swarm_answer, questionId {}. If only the owner can decide it, \
                         set askOwner.",
                        question.id
                    ),
                    sources,
                    at: now(),
                    ..Mail::default()
                },
            )?;
            if !first {
                return Err("This question was asked before. End your answer and wait for its answer.".into());
            }
        }
        store::save_question(db, account, &question)?;
        Ok((question.id, notices, for_owner))
    })?;
    run::notify(asker.control, notices);
    Ok(json!({
        "questionId": id,
        "askedWhom": if for_owner { "owner" } else { "coordinator" },
        "next": "End your answer now. The answer comes as a new turn.",
    }))
}

async fn stop(asker: &Asker<'_>) -> Result<Value, String> {
    asker.coordinates()?;
    let id = text(&asker.call.args, "partId")?;
    let again = asker.call.args["again"] == json!(true);
    let words = asker.call.args["work"]
        .as_str()
        .map(str::trim)
        .unwrap_or_default();
    let part = {
        let db = store::open(asker.control)?;
        goes_on(&store::swarm(&db, &asker.account, &asker.swarm)?)?;
        store::part(&db, &asker.account, &asker.swarm, id)?
    };
    if !again {
        run::stop_part(
            asker.control,
            &asker.account,
            &asker.swarm,
            id,
            "The coordinator stopped it.",
        )
        .await?;
        return Ok(json!({ "ok": true, "state": "stopped" }));
    }
    if !part.state.over() {
        run::stop_part(
            asker.control,
            &asker.account,
            &asker.swarm,
            id,
            "The coordinator starts it again.",
        )
        .await?;
    }
    asker.change(|db| {
        let mut part = store::part(db, &asker.account, &asker.swarm, id)?;
        if !words.is_empty() {
            part.work = short(words, 20_000);
        }
        part.sources.merge(&asker.call.sources);
        run::start_part_again(
            db,
            &asker.account,
            &asker.swarm,
            &mut part,
            "The coordinator starts you again.",
        )?;
        let parts = store::parts(db, &asker.account, &asker.swarm)?
            .into_iter()
            .map(|part| (part.id.clone(), part))
            .collect();
        check_plan(&parts)
    })?;
    Ok(json!({ "ok": true, "state": "queued" }))
}

fn checks_of(args: &Value) -> Result<Vec<Vec<String>>, String> {
    let mut checks = Vec::new();
    for check in args["checks"].as_array().into_iter().flatten() {
        let argv: Vec<String> = check
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|word| word.as_str().map(str::to_owned))
            .collect();
        let fine = argv
            .first()
            .is_some_and(|program| !program.trim().is_empty())
            && argv
                .iter()
                .all(|word| !word.contains('\0') && word.len() <= 2_000);
        if !fine {
            return Err("Give each check as a list of words, the program first.".into());
        }
        checks.push(argv);
    }
    if checks.len() > MOST_CHECKS {
        return Err(format!("Run {MOST_CHECKS} checks at most."));
    }
    Ok(checks)
}

/// Joins what is finished now, without waiting for the loop. A join that is going on already is waited for.
async fn join_finished(asker: &Asker<'_>) -> Result<(), String> {
    let job = format!("join:{}", asker.swarm);
    let mut waited = 0;
    while !asker.control.build.swarms.begin(&job) {
        waited += 1;
        if waited > 120 {
            return Err("Another branch is still being joined. Try again in a minute.".into());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let _working = super::Job {
        control: asker.control.clone(),
        name: job,
    };
    let finished = asker.change(|db| {
        let mut finished = Vec::new();
        for mut part in store::parts(db, &asker.account, &asker.swarm)? {
            let done = part
                .report
                .as_ref()
                .is_some_and(|report| report.outcome == "done");
            // One that couldn't be joined before gets another try, because the coordinator asked for it.
            if part.state == PartState::Blocked && done && !part.branch.is_empty() {
                part.state = PartState::Done;
                part.why.clear();
                part.failures = 0;
                part.conflicts = 0;
            }
            if part.state == PartState::Done && !part.is_in() {
                part.retry_at = 0;
                store::save_part(db, &asker.account, &asker.swarm, &part)?;
                finished.push(part.id);
            }
        }
        Ok(finished)
    })?;
    for part in finished {
        run::join_part(asker.control, &asker.account, &asker.swarm, &part).await?;
    }
    Ok(())
}

async fn integrate(asker: &Asker<'_>) -> Result<Value, String> {
    asker.coordinates()?;
    let checks = checks_of(asker.call.args)?;
    goes_on(&store::swarm(
        &store::open(asker.control)?,
        &asker.account,
        &asker.swarm,
    )?)?;
    join_finished(asker).await?;
    let (swarm, parts) = {
        let db = store::open(asker.control)?;
        (
            store::swarm(&db, &asker.account, &asker.swarm)?,
            store::parts(&db, &asker.account, &asker.swarm)?,
        )
    };
    let of = swarm.clone();
    let (own, head) =
        join::blocking(move || Ok((join::own_checkout(&of)?, join::own_head(&of)?))).await?;
    let swarm = asker.change(|db| {
        let mut swarm = store::swarm(db, &asker.account, &asker.swarm)?;
        swarm.checkout = own.to_string_lossy().into_owned();
        store::save_swarm(db, &asker.account, &swarm)?;
        Ok(swarm)
    })?;
    let mut answer = json!({
        "branch": swarm.branch,
        "checkout": swarm.checkout,
        "head": head,
        "joined": parts.iter().filter(|part| !part.branch.is_empty() && part.is_in())
            .map(|part| part.id.clone()).collect::<Vec<_>>(),
        "notJoined": parts.iter().filter(|part| !part.branch.is_empty() && !part.is_in())
            .map(|part| json!({ "id": part.id, "state": part.state.word(), "why": part.why })).collect::<Vec<_>>(),
    });
    if checks.is_empty() {
        return Ok(answer);
    }
    let (results, changed) = run_checks(asker, &swarm, own, checks).await?;
    answer["checks"] = json!(results
        .iter()
        .map(|result| json!({
            "command": result.argv.join(" "), "state": result.state, "output": result.output,
        }))
        .collect::<Vec<_>>());
    if !changed.is_empty() {
        answer["changedByChecks"] = json!(changed);
        answer["note"] = json!("The checks changed these files. Misty put them back, so nothing of it is in the branch.");
    }
    asker.change(|db| {
        let mut swarm = store::swarm(db, &asker.account, &asker.swarm)?;
        swarm.checked = head;
        swarm.checks = results;
        store::save_swarm(db, &asker.account, &swarm)
    })?;
    Ok(answer)
}

/// Runs the checks, each only when this chat may run that command itself. Its owner is asked where they would be.
async fn run_checks(
    asker: &Asker<'_>,
    swarm: &Swarm,
    own: PathBuf,
    checks: Vec<Vec<String>>,
) -> Result<(Vec<CheckResult>, Vec<String>), String> {
    let job = format!("join:{}", asker.swarm);
    if !asker.control.build.swarms.begin(&job) {
        return Err("Another branch is being joined right now. Run the checks after that.".into());
    }
    let _working = super::Job {
        control: asker.control.clone(),
        name: job,
    };
    let of = swarm.clone();
    if !join::blocking(move || join::is_clean(&of)).await? {
        return Err(format!(
            "Something changed files in {} by hand, so the checks wouldn't say anything about the branch.",
            own.display()
        ));
    }
    let on_machine = run::on_own_computers(asker.control, swarm);
    let mut results = Vec::new();
    for argv in checks {
        let asked = json!({ "argv": argv, "checkKind": "test" });
        let allowed = asker
            .control
            .mcp_server
            .check_local_action(&asker.call.run.run_token, "proof_run", &asked, None)
            .await;
        let mut result = CheckResult {
            argv: argv.clone(),
            state: "not_run".into(),
            output: String::new(),
            at: now(),
        };
        if allowed.allowed {
            let work = async {
                if on_machine {
                    join::check_on_machine(asker.control, swarm, &argv).await
                } else {
                    Ok(join::check(&argv, &own).await)
                }
            };
            let ran = tokio::select! {
                ran = work => ran,
                () = stopped(asker) => Err("The swarm was stopped.".into()),
            };
            match ran {
                Ok(ran) => {
                    result.state = if ran.passed { "passed" } else { "failed" }.into();
                    result.output = ran.output;
                }
                Err(why) => result.output = why,
            }
        } else {
            result.output = allowed.result["content"][0]["text"]
                .as_str()
                .unwrap_or("The owner didn't allow it.")
                .to_owned();
        }
        result.at = now();
        results.push(result);
    }
    let of = swarm.clone();
    let changed = join::blocking(move || join::tidy(&of)).await?;
    Ok((results, changed))
}

/// Ends when the swarm no longer runs, so that a check doesn't outlive it.
async fn stopped(asker: &Asker<'_>) {
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let state = store::open(asker.control)
            .and_then(|db| store::swarm(&db, &asker.account, &asker.swarm))
            .map(|swarm| swarm.state);
        if matches!(
            state,
            Ok(SwarmState::Stopped | SwarmState::Finished | SwarmState::Apart)
        ) {
            return;
        }
    }
}

async fn finish(asker: &Asker<'_>) -> Result<Value, String> {
    asker.coordinates()?;
    let args = &asker.call.args;
    let summary = short(text(args, "summary")?, 8_000);
    let not_checked = short(&words_of(&args["notChecked"]), 2_000);
    let swarm = store::swarm(&store::open(asker.control)?, &asker.account, &asker.swarm)?;
    goes_on(&swarm)?;
    let of = swarm.clone();
    let head = join::blocking(move || join::own_head(&of)).await?;
    let (title, branch, checkout) = asker.change(|db| {
        let mut swarm = store::swarm(db, &asker.account, &asker.swarm)?;
        goes_on(&swarm)?;
        let parts = store::parts(db, &asker.account, &swarm.id)?;
        let busy: Vec<String> = parts
            .iter()
            .filter(|part| !part.state.over() || part.reported.is_some())
            .map(|part| format!("{} ({})", part.id, part.state.word()))
            .collect();
        if !busy.is_empty() {
            return Err(format!(
                "These parts aren't over: {}. Wait for them, or stop them with swarm_stop.",
                busy.join(", ")
            ));
        }
        let loose: Vec<&str> = parts
            .iter()
            .filter(|part| part.state == PartState::Done && !part.is_in())
            .map(|part| part.id.as_str())
            .collect();
        if !loose.is_empty() {
            return Err(format!(
                "These parts aren't joined yet: {}. Call swarm_integrate first.",
                loose.join(", ")
            ));
        }
        if store::open_questions(db, &asker.account, &swarm.id)?
            .iter()
            .any(|question| question.state == "owner")
        {
            return Err("The owner still has to decide something. Wait for that.".into());
        }
        let changed_anything = parts.iter().any(|part| !part.branch.is_empty() && part.is_in());
        let checked = swarm.checked == head
            && !swarm.checks.is_empty()
            && swarm.checks.iter().all(|check| check.state == "passed");
        if changed_anything && !checked && not_checked.is_empty() {
            return Err(
                "The joined branch has no checks that passed. Run them with swarm_integrate, or say in notChecked what \
                 wasn't checked and why."
                    .into(),
            );
        }
        swarm.state = SwarmState::Finished;
        swarm.why.clear();
        swarm.summary = summary;
        swarm.not_checked = not_checked;
        swarm.ended_at = Some(now());
        store::save_swarm(db, &asker.account, &swarm)?;
        store::drop_mail(db, &asker.account, &swarm.id)?;
        store::forget_old_turns(db, &asker.account, &swarm.id)?;
        Ok((swarm.title, swarm.branch, swarm.checkout))
    })?;
    run::notify(
        asker.control,
        vec![run::Notice {
            title: format!("{} is finished", short(&title, 60)),
            body: format!("Its result is on the branch {branch}."),
            severity: NotificationSeverity::Done,
        }],
    );
    run::let_go_of_result_machine(asker.control, &swarm);
    Ok(json!({
        "ok": true, "branch": branch, "checkout": checkout,
        "next": "Tell the owner what was done, what wasn't checked, and that the result is on this branch. Nothing was \
                 pushed, and their own branch is as it was.",
    }))
}

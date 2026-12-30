//! Starting a swarm, and what its owner changes about it: how it works, its notes, which chats belong to it, and the
//! templates new ones begin with. Turning chats into a swarm and back changes only what is written down here. The chats
//! themselves, their branches and their files stay as they are.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use rusqlite::Connection;
use serde_json::{json, Value};

use super::store::{
    self, Note, Part, PartState, Place, Setup, Swarm, SwarmState, Template, TemplatePart, Turn,
    TurnState, COORDINATOR,
};
use super::{
    join, learn_members, now, run, short, talk, text, Caller, RemoteControl, MOST_PARTS,
    MOST_RUNNING,
};
use crate::engine::EngineKind;
use crate::host::build::chats;
use crate::host::remote::remote_control::random_id;
use crate::host::runs::wakes::WakeSources;

const MOST_GOAL: usize = 12_000;
const MOST_INSTRUCTIONS: usize = 4_000;
const LEAST_LIMIT: u64 = 10_000;
const MOST_TEMPLATES: usize = 50;

/// What the coordinator is told in its owner's first message.
const COORDINATE: &str = "You coordinate this swarm. Look at the project first. Then split the work into parts with \
swarm_plan: each part gets its own chat, its own branch and complete instructions, says which files only it changes, and \
names the parts it waits for. Parts that wait for nothing run at the same time. Keep decisions everybody needs with \
swarm_note. Don't do the parts' work yourself, and don't start other agents for it.\n\nAfter planning, end your answer. \
You get a new turn when a chat reports, asks something or needs help. Answer questions with swarm_answer, and pass on \
with askOwner what only I can decide. Finished branches are joined by themselves. When all parts are in, run the \
repository's own checks with swarm_integrate, and end with swarm_finish and a short report for me.";

fn engine_known(engine: &str) -> bool {
    engine.is_empty() || EngineKind::ALL.iter().any(|kind| kind.id() == engine)
}

/// Changes only what `asked` names, so a window that knows less than this never takes something away.
pub(super) fn change_setup(setup: &mut Setup, asked: &Value) -> Result<(), String> {
    let words = |name: &str| asked[name].as_str().map(|text| text.trim().to_owned());
    if !asked["max_running"].is_null() {
        let most = asked["max_running"]
            .as_u64()
            .and_then(|most| usize::try_from(most).ok())
            .filter(|most| (1..=MOST_RUNNING).contains(most))
            .ok_or_else(|| format!("Between 1 and {MOST_RUNNING} chats can work at once."))?;
        setup.max_running = most;
    }
    if let Some(limit) = asked.get("token_limit") {
        setup.token_limit = match limit {
            Value::Null => None,
            limit => Some(
                limit
                    .as_u64()
                    .filter(|limit| *limit >= LEAST_LIMIT)
                    .ok_or_else(|| format!("Set a limit of {LEAST_LIMIT} tokens or more."))?,
            ),
        };
    }
    if let Some(engine) = words("engine") {
        if !engine_known(&engine) {
            return Err("Misty doesn't know that agent.".into());
        }
        if engine != setup.engine {
            // A model belongs to its agent.
            setup.model.clear();
            setup.effort.clear();
        }
        setup.engine = engine;
    }
    if let Some(model) = words("model") {
        setup.model = short(&model, 200);
    }
    if let Some(effort) = words("effort") {
        setup.effort = short(&effort, 60);
    }
    if let Some(place) = words("place") {
        setup.place = match place.as_str() {
            "worktree" => Place::Worktree,
            "machine" => Place::Machine,
            _ => {
                return Err(
                    "A swarm's chats work in a worktree or on computers of their own.".into(),
                )
            }
        };
    }
    if let Some(size) = words("machine_size") {
        if !["", "small", "medium", "large", "extra_large"].contains(&size.as_str()) {
            return Err("This isn't a size.".into());
        }
        setup.machine_size = size;
    }
    if let Some(instructions) = words("instructions") {
        if instructions.len() > MOST_INSTRUCTIONS {
            return Err(
                "These instructions are too long. Put the details in a file and name it.".into(),
            );
        }
        setup.instructions = instructions;
    }
    Ok(())
}

pub(super) fn is_chat(conversation: &str) -> bool {
    (4..=128).contains(&conversation.len())
        && conversation
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// A short name for the branches, from the goal's first words.
fn slug(title: &str) -> String {
    let mut slug = String::new();
    for character in title.to_lowercase().chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 28 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "work" } else { slug };
    format!("{slug}-{}", &random_id("")[..6])
}

fn first_line(goal: &str) -> String {
    short(
        goal.lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or(goal),
        70,
    )
}

async fn tokens_of(control: &Arc<RemoteControl>, conversation: &str) -> u64 {
    let ask = json!({ "ask": "state", "conversation": conversation });
    chats::handle(control, ask, Caller::App)
        .await
        .ok()
        .and_then(|state| state["spent"]["tokens"].as_u64())
        .unwrap_or(0)
}

/// Makes a chat the coordinator of a new swarm. The answer has the message its owner sends to it, which starts it.
pub(super) async fn start(
    control: &Arc<RemoteControl>,
    account: &str,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let conversation = text(asked, "conversation")?.to_owned();
    let goal = text(asked, "goal")?.to_owned();
    if !is_chat(&conversation) {
        return Err("Only a Build chat can have a swarm.".into());
    }
    if goal.len() > MOST_GOAL {
        return Err("That goal is too long. Put the details in a file and name it.".into());
    }
    if control.build.swarms.has(&conversation) {
        return Err("This chat already belongs to a swarm.".into());
    }
    let folder = match control.wakes.load_chat_wake_context(&conversation)? {
        Some(context) if !context.folder.is_empty() => context.folder,
        // A chat without a message has no folder of its own yet, so its window says which one it will have.
        _ => {
            caller
                .only_here()
                .map_err(|_| "Send this chat a message first, then start the swarm.".to_owned())?;
            text(asked, "folder")?.to_owned()
        }
    };
    if !Path::new(&folder).is_absolute() {
        return Err("Start a swarm on the computer its folder is on.".into());
    }
    let mut setup = Setup::default();
    let mut rules = Vec::new();
    let mut parts = Vec::new();
    if let Some(id) = asked["template"].as_str().filter(|id| !id.is_empty()) {
        let template = template(control, account, id)?;
        setup = template.setup;
        rules = template.rules;
        parts = template.parts;
    }
    change_setup(&mut setup, asked)?;
    let start = join::blocking(move || join::start_of(Path::new(&folder))).await?;
    let used = tokens_of(control, &conversation).await;
    let title = asked["title"]
        .as_str()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map_or_else(|| first_line(&goal), |title| short(title, 100));
    let swarm = Swarm {
        id: random_id("swarm_"),
        branch: format!("{}{}/result", join::BRANCHES, slug(&title)),
        title,
        goal: goal.clone(),
        coordinator: conversation.clone(),
        setup,
        folder: start.folder,
        base: start.base,
        base_branch: start.base_branch,
        coordinator_tokens: used,
        coordinator_before: used,
        created_at: now(),
        ..Swarm::default()
    };
    store::change(control, |db| {
        if store::members(db)?
            .iter()
            .any(|(of, _, _)| *of == conversation)
        {
            return Err("This chat already belongs to a swarm.".into());
        }
        store::save_swarm(db, account, &swarm)?;
        for (at, rule) in rules.iter().enumerate() {
            store::save_note(
                db,
                account,
                &swarm.id,
                &owner_note(&format!("rule-{}", at + 1), "rule", rule),
            )?;
        }
        Ok(())
    })?;
    learn_members(control)?;
    control.build.swarms.poke();
    control.tell_swarm_changed(&swarm.id);
    Ok(json!({
        "swarm": swarm.id,
        "unsaved": start.unsaved,
        "first_message": first_message(&goal, &parts),
    }))
}

fn first_message(goal: &str, parts: &[TemplatePart]) -> String {
    let mut message = format!("{goal}\n\n{COORDINATE}");
    if !parts.is_empty() {
        message.push_str(
            "\n\nBegin with this plan, and change it where this goal needs something else:",
        );
        for part in parts {
            let after = if part.depends_on.is_empty() {
                String::new()
            } else {
                format!(", after {}", part.depends_on.join(", "))
            };
            message.push_str(&format!(
                "\n- {} \"{}\"{after}: {}",
                part.id, part.title, part.work
            ));
        }
    }
    message
}

fn owner_note(name: &str, kind: &str, words: &str) -> Note {
    Note {
        name: name.to_owned(),
        kind: kind.to_owned(),
        text: words.to_owned(),
        by: "owner".into(),
        sources: WakeSources::default(),
        updated_at: now(),
    }
}

/// Changes a swarm's title, goal or setup.
pub(super) fn set(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    asked: &Value,
) -> Result<(), String> {
    let goes_on = store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        if let Some(title) = asked["title"]
            .as_str()
            .map(str::trim)
            .filter(|title| !title.is_empty())
        {
            swarm.title = short(title, 100);
        }
        if let Some(goal) = asked["goal"]
            .as_str()
            .map(str::trim)
            .filter(|goal| !goal.is_empty())
        {
            if goal.len() > MOST_GOAL {
                return Err("That goal is too long. Put the details in a file and name it.".into());
            }
            if goal != swarm.goal {
                swarm.goal = goal.to_owned();
                if swarm.state == SwarmState::Running {
                    run::write_to(
                        db,
                        account,
                        id,
                        COORDINATOR,
                        "news",
                        "the owner",
                        format!("The owner changed the goal of the swarm. It is now:\n{goal}\nChange the plan where it has to."),
                        WakeSources::default(),
                    )?;
                }
            }
        }
        change_setup(&mut swarm.setup, asked)?;
        // Raising the limit is what lets it go on.
        let raised = swarm.at_limit
            && match swarm.setup.token_limit {
                None => true,
                Some(most) => {
                    run::tokens_used(db, account, &swarm, &store::parts(db, account, id)?)? < most
                }
            };
        store::save_swarm(db, account, &swarm)?;
        Ok(raised)
    })?;
    if goes_on {
        run::go_on(control, account, id)?;
    }
    control.build.swarms.poke();
    control.tell_swarm_changed(id);
    Ok(())
}

pub(super) fn set_note(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    asked: &Value,
) -> Result<Value, String> {
    let words = text(asked, "text")?;
    if words.len() > 2_000 {
        return Err("Keep it under 2,000 characters. Every chat of the swarm reads it.".into());
    }
    let kind = if asked["kind"] == json!("rule") {
        "rule"
    } else {
        "note"
    };
    let name = match asked["name"].as_str().map(str::trim) {
        Some(name) if !name.is_empty() && name.len() <= 60 => name.to_owned(),
        _ => format!("owner-{}", &random_id("")[..8]),
    };
    store::change(control, |db| {
        store::swarm(db, account, id)?;
        let notes = store::notes(db, account, id)?;
        if notes.len() >= 60 && !notes.iter().any(|note| note.name == name) {
            return Err("There are 60 notes already. Remove one first.".into());
        }
        store::save_note(db, account, id, &owner_note(&name, kind, words))
    })?;
    control.tell_swarm_changed(id);
    Ok(json!({ "name": name }))
}

/// The other chats of the swarm keep working. What waits for this one no longer does.
fn forget_part(db: &Connection, account: &str, id: &str, part_id: &str) -> Result<(), String> {
    for mut other in store::parts(db, account, id)? {
        if other.depends_on.iter().any(|on| on == part_id) {
            other.depends_on.retain(|on| on != part_id);
            store::save_part(db, account, id, &other)?;
        }
    }
    store::drop_part(db, account, id, part_id)
}

fn close_turns(
    db: &Connection,
    account: &str,
    id: &str,
    part: Option<&str>,
) -> Result<Vec<Turn>, String> {
    let mut closed = Vec::new();
    for turn in store::open_turns(db, account, id)? {
        if part.is_some_and(|part| part != turn.part) {
            continue;
        }
        store::save_turn(
            db,
            account,
            &Turn {
                state: TurnState::Over,
                ..turn.clone()
            },
        )?;
        closed.push(turn);
    }
    Ok(closed)
}

/// Turns that were given and didn't start yet don't start any more. One that runs goes on as an ordinary turn.
fn take_back(control: &RemoteControl, turns: &[Turn]) {
    for turn in turns {
        if !control.is_target_busy(&turn.conversation) {
            let _ = control.wakes.stop_family(&turn.family, "swarm_apart");
        }
    }
}

/// Lets one of the owner's own chats work in the swarm. It keeps its folder and its branch.
pub(super) async fn add_chat(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    asked: &Value,
) -> Result<Value, String> {
    let conversation = text(asked, "conversation")?.to_owned();
    if !is_chat(&conversation) {
        return Err("Only a Build chat can join a swarm.".into());
    }
    let context = control
        .wakes
        .load_chat_wake_context(&conversation)?
        .ok_or("Send this chat a message first, so that Misty knows its agent and folder.")?;
    let swarm = store::swarm(&store::open(control)?, account, id)?;
    if swarm.state == SwarmState::Stopped || swarm.state == SwarmState::Finished {
        return Err("This swarm is over. Let it go on first.".into());
    }
    if run::on_own_computers(control, &swarm) && !control.build.machines.has(&conversation) {
        return Err(
            "This swarm's chats work on computers of their own, and this chat doesn't.".into(),
        );
    }
    let (of, checkout) = (swarm.folder.clone(), context.folder.clone());
    let branch = join::blocking(move || join::own_branch_of(&of, Path::new(&checkout))).await?;
    let is_foreign = !branch.starts_with(join::BRANCHES);
    if !branch.is_empty()
        && control.build.machines.has(&conversation)
        && (is_foreign || !run::on_own_computers(control, &swarm))
    {
        // Misty commits for a chat without Git, and it only writes to branches a swarm made. What comes from a small
        // computer is also never joined where this computer would run it.
        return Err(
            "This chat works on a computer of its own, so Misty can't join its branch.".into(),
        );
    }
    let used = tokens_of(control, &conversation).await;
    let title = asked["title"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let work = asked["work"].as_str().unwrap_or_default().trim().to_owned();
    if work.len() > MOST_GOAL {
        return Err("That is too long. Put the details in a file and name it.".into());
    }
    let part = store::change(control, |db| {
        if store::members(db)?
            .iter()
            .any(|(of, _, _)| *of == conversation)
        {
            return Err("This chat already belongs to a swarm.".into());
        }
        let parts = store::parts(db, account, id)?;
        if parts.len() >= MOST_PARTS {
            return Err(format!("A swarm can have {MOST_PARTS} chats at most."));
        }
        let taken = |name: &str| parts.iter().any(|part| part.id == name);
        let part_id = (1..)
            .map(|at| format!("chat-{at}"))
            .find(|name| !taken(name))
            .ok_or("There is no room for another chat.")?;
        let title = if title.is_empty() {
            "Chat".to_owned()
        } else {
            short(&title, 100)
        };
        let mut part = Part {
            id: part_id,
            title,
            conversation: conversation.clone(),
            branch,
            checkout: context.folder.clone(),
            engine: context.engine.clone(),
            model: context.model.clone(),
            state: PartState::Idle,
            started: true,
            joined_chat: true,
            tokens: used,
            tokens_before: used,
            sources: context.sources(),
            created_at: now(),
            position: parts.iter().map(|part| part.position).max().unwrap_or(0) + 1,
            ..Part::default()
        };
        if work.is_empty() {
            store::save_part(db, account, id, &part)?;
        } else {
            part.work = work;
            run::start_part_again(db, account, id, &mut part, "You belong to a swarm now.")?;
        }
        if swarm.state == SwarmState::Running {
            run::write_to(
                db,
                account,
                id,
                COORDINATOR,
                "news",
                "Misty",
                format!(
                    "The owner added their chat \"{}\" ({}) to the swarm. Give it work with swarm_plan if it can help.",
                    part.title, part.id
                ),
                WakeSources::default(),
            )?;
        }
        Ok(part.id)
    })?;
    learn_members(control)?;
    control.build.swarms.poke();
    control.tell_swarm_changed(id);
    Ok(json!({ "part": part }))
}

/// Takes a chat out of the swarm. It stays in the Build list as an ordinary chat.
pub(super) fn let_chat_go(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    part_id: &str,
) -> Result<(), String> {
    let turns = store::change(control, |db| {
        let part = store::part(db, account, id, part_id)?;
        if part.state == PartState::Preparing {
            return Err("This chat is just being made. Try again in a moment.".into());
        }
        let turns = close_turns(db, account, id, Some(part_id))?;
        for mut question in store::open_questions(db, account, id)? {
            if question.part == part_id {
                question.state = "closed".into();
                store::save_question(db, account, &question)?;
            }
        }
        forget_part(db, account, id, part_id)?;
        let swarm = store::swarm(db, account, id)?;
        if swarm.state == SwarmState::Running {
            run::write_to(
                db,
                account,
                id,
                COORDINATOR,
                "news",
                "Misty",
                format!(
                    "The owner took \"{}\" ({}) out of the swarm. {}",
                    part.title,
                    part.id,
                    if part.is_in() && !part.branch.is_empty() {
                        "What it did is joined already."
                    } else {
                        "Nothing of it is in the swarm's branch. Change the plan if something is missing now."
                    }
                ),
                WakeSources::default(),
            )?;
        }
        Ok(turns)
    })?;
    take_back(control, &turns);
    learn_members(control)?;
    control.build.swarms.poke();
    control.tell_swarm_changed(id);
    Ok(())
}

/// Makes all chats of a swarm ordinary ones. `together` brings the swarm back as it was.
pub(super) fn take_apart(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
) -> Result<(), String> {
    let (swarm, turns) = store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        if swarm.state == SwarmState::Apart {
            return Ok((swarm, Vec::new()));
        }
        swarm.state_before = Some(swarm.state);
        swarm.state = SwarmState::Apart;
        store::save_swarm(db, account, &swarm)?;
        for mut part in store::parts(db, account, id)? {
            if !part.state.over() {
                part.with_swarm = true;
                part.state = PartState::Stopped;
                store::save_part(db, account, id, &part)?;
            }
        }
        let turns = close_turns(db, account, id, None)?;
        Ok((swarm, turns))
    })?;
    take_back(control, &turns);
    learn_members(control)?;
    run::let_go_of_result_machine(control, &swarm);
    control.tell_swarm_changed(id);
    Ok(())
}

pub(super) fn bring_together(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
) -> Result<(), String> {
    let goes_on = store::change(control, |db| {
        let mut swarm = store::swarm(db, account, id)?;
        if swarm.state != SwarmState::Apart {
            return Ok(false);
        }
        let mine: Vec<String> = store::parts(db, account, id)?
            .into_iter()
            .map(|part| part.conversation)
            .chain([swarm.coordinator.clone()])
            .collect();
        if store::members(db)?
            .iter()
            .any(|(of, _, _)| mine.contains(of))
        {
            return Err("One of its chats belongs to another swarm now.".into());
        }
        let before = swarm.state_before.take().unwrap_or(SwarmState::Stopped);
        let runs = before == SwarmState::Running;
        swarm.state = if runs { SwarmState::Stopped } else { before };
        store::save_swarm(db, account, &swarm)?;
        Ok(runs)
    })?;
    learn_members(control)?;
    if goes_on {
        run::go_on(control, account, id)?;
    }
    control.build.swarms.poke();
    control.tell_swarm_changed(id);
    Ok(())
}

/// Pins, the order and the section, of a swarm or of one chat in it.
pub(super) fn arrange(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    asked: &Value,
) -> Result<(), String> {
    let section = asked["section"].as_str().map(|name| short(name, 60));
    let (pinned, position) = (asked["pinned"].as_bool(), asked["position"].as_i64());
    store::change(control, |db| {
        if let Some(part) = asked["part"].as_str().filter(|part| !part.is_empty()) {
            let mut part = store::part(db, account, id, part)?;
            part.pinned = pinned.unwrap_or(part.pinned);
            part.position = position.unwrap_or(part.position);
            part.section = section.unwrap_or(part.section);
            return store::save_part(db, account, id, &part);
        }
        // The whole order in one go, so two windows can't mix theirs.
        if let Some(order) = asked["order"].as_array() {
            for (at, part) in order.iter().filter_map(Value::as_str).enumerate() {
                if let Ok(mut part) = store::part(db, account, id, part) {
                    part.position = i64::try_from(at).unwrap_or(i64::MAX);
                    store::save_part(db, account, id, &part)?;
                }
            }
            return Ok(());
        }
        let mut swarm = store::swarm(db, account, id)?;
        swarm.pinned = pinned.unwrap_or(swarm.pinned);
        swarm.position = position.unwrap_or(swarm.position);
        swarm.section = section.unwrap_or(swarm.section);
        store::save_swarm(db, account, &swarm)
    })?;
    control.tell_swarm_changed(id);
    Ok(())
}

fn part_of(id: &str, title: &str, work: &str, depends_on: &[&str]) -> TemplatePart {
    TemplatePart {
        id: id.to_owned(),
        title: title.to_owned(),
        work: work.to_owned(),
        depends_on: depends_on.iter().map(|on| (*on).to_owned()).collect(),
    }
}

/// The ones Misty comes with. They can be used, and not changed.
fn built_in() -> Vec<Template> {
    let make = |id: &str, name: &str, max_running, rules: &[&str], parts| Template {
        id: format!("misty-{id}"),
        name: name.to_owned(),
        setup: Setup {
            max_running,
            ..Setup::default()
        },
        rules: rules.iter().map(|rule| (*rule).to_owned()).collect(),
        parts,
        ..Template::default()
    };
    vec![
        make(
            "feature",
            "Build a feature",
            3,
            &["Agree on shared types and names in a note before anyone builds on them."],
            vec![
                part_of("base", "Shared base", "Make the shared types, data and interfaces the other parts build on, and note them for everyone.", &[]),
                part_of("logic", "Logic", "Build the logic on the shared base, with tests for it.", &["base"]),
                part_of("screens", "Screens", "Build the screens on the shared base, in the style the project already has.", &["base"]),
                part_of("review", "Review", "Read everything the others did together, fix what doesn't fit, and test the whole way from the screen to the data and back.", &["logic", "screens"]),
            ],
        ),
        make(
            "bugs",
            "Fix a list of bugs",
            4,
            &["One bug per chat. Show that the bug is there before you fix it, and that it is gone after."],
            Vec::new(),
        ),
        make(
            "move",
            "Change something everywhere",
            4,
            &["Change only what the rule says. Report every place that doesn't fit it instead of guessing."],
            vec![
                part_of("example", "First example", "Make the change in one place, and write the rule for all others in your report.", &[]),
            ],
        ),
    ]
}

pub(super) fn all_templates(
    control: &RemoteControl,
    account: &str,
) -> Result<Vec<Template>, String> {
    let mut all = store::templates(&store::open(control)?, account)?;
    all.retain(|template| !template.removed);
    all.extend(built_in());
    Ok(all)
}

fn template(control: &RemoteControl, account: &str, id: &str) -> Result<Template, String> {
    all_templates(control, account)?
        .into_iter()
        .find(|template| template.id == id)
        .ok_or_else(|| "That template isn't there any more.".to_owned())
}

/// Keeps a template: a new one, a changed one, or one made from a swarm.
pub(super) fn save_template(
    control: &Arc<RemoteControl>,
    account: &str,
    asked: &Value,
) -> Result<Value, String> {
    let name = short(text(asked, "name")?, 60);
    let id = asked["id"].as_str().map(str::trim).unwrap_or_default();
    if id.starts_with("misty-") {
        return Err("This template comes with Misty, so it stays as it is.".into());
    }
    let saved = store::change(control, |db| {
        let mut kept = store::templates(db, account)?;
        kept.retain(|template| !template.removed);
        let mut template = match kept.iter().find(|template| template.id == id) {
            Some(template) => template.clone(),
            None if kept.len() >= MOST_TEMPLATES => {
                return Err(format!(
                    "There are {MOST_TEMPLATES} templates already. Remove one first."
                ));
            }
            None if !id.is_empty() => return Err("That template isn't there any more.".into()),
            None => Template {
                id: random_id("template_"),
                ..Template::default()
            },
        };
        template.name = name;
        if let Some(from) = asked["swarm"].as_str().filter(|from| !from.is_empty()) {
            let swarm = store::swarm(db, account, from)?;
            template.setup = swarm.setup;
            template.rules = store::notes(db, account, from)?
                .into_iter()
                .filter(|note| note.kind == "rule")
                .map(|note| note.text)
                .collect();
            template.parts = store::parts(db, account, from)?
                .into_iter()
                .filter(|part| !part.joined_chat)
                .map(|part| TemplatePart {
                    id: part.id,
                    title: part.title,
                    work: short(&part.work, 1_500),
                    depends_on: part.depends_on,
                })
                .collect();
        }
        change_setup(&mut template.setup, asked)?;
        if let Some(rules) = asked["rules"].as_array() {
            template.rules = rules
                .iter()
                .filter_map(Value::as_str)
                .map(|rule| short(rule, 2_000))
                .filter(|rule| !rule.is_empty())
                .take(20)
                .collect();
        }
        if let Some(parts) = asked["parts"].as_array() {
            template.parts = serde_json::from_value(Value::Array(parts.clone()))
                .map_err(|_| "These parts can't be read.".to_owned())?;
        }
        check_parts(&template.parts)?;
        template.updated_at = now();
        store::save_template(db, account, &template)?;
        Ok(template)
    })?;
    control.tell_build("swarms", json!({ "type": "templates" }));
    Ok(json!({ "id": saved.id }))
}

fn check_parts(parts: &[TemplatePart]) -> Result<(), String> {
    let mut plan = BTreeMap::new();
    for part in parts {
        if !talk::is_part_id(&part.id) || part.title.trim().is_empty() {
            return Err("Each part needs an ID in small letters, and a title.".into());
        }
        let planned = Part {
            id: part.id.clone(),
            depends_on: part.depends_on.clone(),
            ..Part::default()
        };
        if plan.insert(part.id.clone(), planned).is_some() {
            return Err(format!("Two parts have the ID {}.", part.id));
        }
    }
    talk::check_plan(&plan)
}

/// Takes a template away, or brings back the one that was taken away last.
pub(super) fn remove_template(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    removed: bool,
) -> Result<(), String> {
    store::change(control, |db| {
        for mut template in store::templates(db, account)? {
            if template.id == id {
                template.removed = removed;
                store::save_template(db, account, &template)?;
            } else if removed && template.removed {
                store::drop_template(db, account, &template.id)?;
            }
        }
        Ok(())
    })?;
    control.tell_build("swarms", json!({ "type": "templates" }));
    Ok(())
}

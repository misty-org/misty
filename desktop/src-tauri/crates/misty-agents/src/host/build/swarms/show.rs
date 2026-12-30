//! What a window, a phone and the chats themselves see of a swarm. An answer to a phone has to stay small, so each one
//! is kept under a size, and longer texts are read one part at a time.

use std::sync::Arc;

use serde_json::{json, Value};

use super::store::{self, Part, PartState, Place, Setup, Swarm, Template, COORDINATOR};
use super::{lock, now, run, setup, short, RemoteControl, MOST_PARTS, MOST_ROUNDS, MOST_RUNNING};

/// The most one answer weighs, with room for what is put around it on the way to a phone.
const MOST_BYTES: usize = 11_000;

fn size_of(value: &Value) -> usize {
    value.to_string().len()
}

/// Takes as many from `after` on as fit. Answers them, and where the next answer goes on.
fn that_fit(items: Vec<Value>, after: usize, most: usize) -> (Vec<Value>, Option<usize>) {
    let count = items.len();
    let mut used = 0;
    let mut taken = Vec::new();
    for item in items.into_iter().skip(after) {
        let size = size_of(&item) + 1;
        if !taken.is_empty() && used + size > most {
            break;
        }
        used += size;
        taken.push(item);
    }
    let next = after + taken.len();
    (taken, (next < count).then_some(next))
}

fn after(asked: &Value) -> usize {
    asked["after"]
        .as_u64()
        .and_then(|after| usize::try_from(after).ok())
        .unwrap_or(0)
}

pub(super) fn setup_json(setup: &Setup) -> Value {
    json!({
        "max_running": setup.max_running,
        "token_limit": setup.token_limit,
        "engine": setup.engine,
        "model": setup.model,
        "effort": setup.effort,
        "place": if setup.place == Place::Machine { "machine" } else { "worktree" },
        "machine_size": setup.machine_size,
        "instructions": setup.instructions,
    })
}

/// The questions Misty's own tools ask about these chats. Its owner answers them with a signature.
fn misty_asks(control: &RemoteControl, conversation: &str) -> Vec<(String, String)> {
    control
        .wakes
        .list_pending_questions()
        .unwrap_or_default()
        .into_iter()
        .filter(|question| question.target == conversation)
        .map(|question| {
            let words = if question.summary.is_empty() {
                question.action
            } else {
                question.summary
            };
            (question.question_id, words)
        })
        .collect()
}

/// How many things in this swarm wait for the owner.
fn needs_owner(
    control: &RemoteControl,
    db: &rusqlite::Connection,
    account: &str,
    swarm: &Swarm,
    parts: &[Part],
) -> Result<usize, String> {
    let decisions = store::open_questions(db, account, &swarm.id)?
        .iter()
        .filter(|question| question.state == "owner")
        .count();
    let asks: usize = std::iter::once(swarm.coordinator.as_str())
        .chain(parts.iter().map(|part| part.conversation.as_str()))
        .map(|chat| {
            control.build.swarms.heard.asks_of(chat).len() + misty_asks(control, chat).len()
        })
        .sum();
    Ok(decisions + asks + usize::from(swarm.at_limit))
}

fn brief(
    control: &RemoteControl,
    db: &rusqlite::Connection,
    account: &str,
    swarm: &Swarm,
    parts: &[Part],
) -> Result<Value, String> {
    let count = |is: fn(&Part) -> bool| parts.iter().filter(|part| is(part)).count();
    Ok(json!({
        "id": swarm.id,
        "title": swarm.title,
        "state": swarm.state.word(),
        "why": short(&swarm.why, 200),
        "at_limit": swarm.at_limit,
        "coordinator": swarm.coordinator,
        "parts": parts.len(),
        "done": count(|part| part.state == PartState::Done),
        "working": count(|part| matches!(part.state, PartState::Working | PartState::Preparing)),
        "needs_you": needs_owner(control, db, account, swarm, parts)?,
        "tokens": run::tokens_used(db, account, swarm, parts)?,
        "token_limit": swarm.setup.token_limit,
        "pinned": swarm.pinned,
        "section": swarm.section,
        "position": swarm.position,
        "created_at": swarm.created_at,
        "ended_at": swarm.ended_at,
    }))
}

/// The owner's swarms, and which chats belong to them.
pub(super) fn list(control: &RemoteControl, account: &str, asked: &Value) -> Result<Value, String> {
    let db = store::open(control)?;
    let mut items = Vec::new();
    for swarm in store::swarms(&db, account)? {
        let parts = store::parts(&db, account, &swarm.id)?;
        let mut item = brief(control, &db, account, &swarm, &parts)?;
        item["chats"] = json!(parts
            .iter()
            .map(|part| json!([part.conversation, part.id, part.state.word()]))
            .collect::<Vec<_>>());
        items.push(item);
    }
    let (swarms, next) = that_fit(items, after(asked), MOST_BYTES);
    Ok(json!({ "swarms": swarms, "next": next }))
}

fn part_json(part: &Part, helpers: u64, words: usize) -> Value {
    json!({
        "id": part.id,
        "title": short(&part.title, words.max(24)),
        "state": part.state.word(),
        "why": short(&part.why, words),
        "depends_on": part.depends_on,
        "engine": part.engine,
        "model": part.model,
        "conversation": part.conversation,
        "branch": part.branch,
        "joined": part.is_in() && !part.branch.is_empty(),
        "started": part.started,
        "own_chat": part.joined_chat,
        "tokens": part.tokens.saturating_sub(part.tokens_before) + helpers,
        "retry_at": (part.retry_at > now()).then_some(part.retry_at),
        "started_at": part.started_at,
        "ended_at": part.ended_at,
        "pinned": part.pinned,
        "section": part.section,
        "position": part.position,
    })
}

/// One swarm: how it stands, how it works, and its plan. Texts get shorter until it all fits.
pub(super) fn state(control: &RemoteControl, account: &str, id: &str) -> Result<Value, String> {
    let db = store::open(control)?;
    let swarm = store::swarm(&db, account, id)?;
    let parts = store::parts(&db, account, id)?;
    let turns = store::open_turns(&db, account, id)?;
    let helpers = store::helpers(&db, account, id)?;
    let of = |part: &str| -> u64 {
        helpers
            .iter()
            .filter(|(whose, _, _)| whose == part)
            .map(|(_, _, tokens)| *tokens)
            .sum()
    };
    let taken = run::places_taken(control, &swarm, &parts, &turns);
    let mut answer = brief(control, &db, account, &swarm, &parts)?;
    answer["goal"] = json!(short(&swarm.goal, 1_200));
    answer["setup"] = setup_json(&swarm.setup);
    answer["setup"]["instructions"] = json!(short(&swarm.setup.instructions, 400));
    answer["taken"] = json!(taken);
    answer["branch"] = json!(swarm.branch);
    answer["base_branch"] = json!(swarm.base_branch);
    answer["checkout"] = json!(swarm.checkout);
    answer["folder"] = json!(swarm.folder);
    answer["coordinator_rests"] = json!(swarm.coordinator_rests);
    answer["coordinator_engine"] = json!(control
        .wakes
        .load_chat_wake_context(&swarm.coordinator)?
        .map(|context| context.engine)
        .unwrap_or_default());
    answer["coordinator_tokens"] = json!(
        swarm
            .coordinator_tokens
            .saturating_sub(swarm.coordinator_before)
            + of(COORDINATOR)
    );
    answer["checks_passed"] = if swarm.checks.is_empty() {
        Value::Null
    } else {
        json!(swarm.checks.iter().all(|check| check.state == "passed"))
    };
    answer["most_running"] = json!(MOST_RUNNING);
    answer["most_parts"] = json!(MOST_PARTS);
    for words in [200, 90, 40, 0] {
        answer["plan"] = json!(parts
            .iter()
            .map(|part| part_json(part, of(&part.id), words))
            .collect::<Vec<_>>());
        if size_of(&answer) <= MOST_BYTES {
            break;
        }
        answer["goal"] = json!(short(&swarm.goal, 300));
        answer["setup"]["instructions"] = json!(short(&swarm.setup.instructions, 100));
    }
    if size_of(&answer) > MOST_BYTES {
        // The rest of each part is in `part`.
        for part in answer["plan"].as_array_mut().into_iter().flatten() {
            for left_out in ["branch", "section", "model", "started_at", "ended_at"] {
                if let Some(part) = part.as_object_mut() {
                    part.remove(left_out);
                }
            }
        }
    }
    Ok(answer)
}

/// Texts that are read whole on their own: the goal and the instructions, for changing them.
pub(super) fn texts(control: &RemoteControl, account: &str, id: &str) -> Result<Value, String> {
    let swarm = store::swarm(&store::open(control)?, account, id)?;
    Ok(json!({
        "goal": short(&swarm.goal, 5_000),
        // A goal that was cut here can be read, and isn't changed from what is left of it.
        "goal_cut": swarm.goal.trim().len() > 5_000,
        "instructions": swarm.setup.instructions,
    }))
}

/// One part, with its work and its report.
pub(super) fn part(
    control: &RemoteControl,
    account: &str,
    id: &str,
    part_id: &str,
) -> Result<Value, String> {
    let db = store::open(control)?;
    let part = store::part(&db, account, id, part_id)?;
    let helpers: u64 = store::helpers(&db, account, id)?
        .iter()
        .filter(|(whose, _, _)| *whose == part.id)
        .map(|(_, _, tokens)| *tokens)
        .sum();
    let mut answer = part_json(&part, helpers, 400);
    answer["work"] = json!(short(&part.work, 4_000));
    answer["files"] = json!(short(&part.files.join("\n"), 1_200));
    answer["strayed"] = json!(short(&part.strayed.join("\n"), 800));
    answer["checkout"] = json!(part.checkout);
    answer["report"] = part.report.as_ref().map_or(Value::Null, |report| {
        json!({
            "outcome": report.outcome,
            "summary": short(&report.summary, 3_000),
            "not_checked": short(&report.not_checked, 600),
            "at": report.at,
        })
    });
    Ok(answer)
}

/// Everything that waits for the owner, from every chat of the swarm.
pub(super) fn asks(
    control: &RemoteControl,
    account: &str,
    id: &str,
    asked: &Value,
) -> Result<Value, String> {
    let db = store::open(control)?;
    let swarm = store::swarm(&db, account, id)?;
    let parts = store::parts(&db, account, id)?;
    let mut items = Vec::new();
    for question in store::open_questions(&db, account, id)? {
        if question.state != "owner" {
            continue;
        }
        items.push(json!({
            "kind": "decision",
            "id": question.id,
            "part": question.part,
            "text": short(&question.text, 1_500),
            "options": question.options,
            "at": question.owner_since,
        }));
    }
    let chats = std::iter::once((COORDINATOR, swarm.coordinator.as_str())).chain(
        parts
            .iter()
            .map(|part| (part.id.as_str(), part.conversation.as_str())),
    );
    for (part, conversation) in chats {
        for ask in control.build.swarms.heard.asks_of(conversation) {
            // Something this long is read and answered in the chat itself.
            let asked = if size_of(&ask.asked) > 6_000 {
                Value::Null
            } else {
                ask.asked
            };
            items.push(json!({
                "kind": ask.kind,
                "id": ask.request,
                "part": part,
                "conversation": conversation,
                "asked": asked,
                "at": ask.at,
            }));
        }
        for (question, words) in misty_asks(control, conversation) {
            items.push(json!({
                "kind": "misty",
                "id": question,
                "part": part,
                "conversation": conversation,
                "text": short(&words, 600),
            }));
        }
    }
    let (asks, next) = that_fit(items, after(asked), MOST_BYTES);
    Ok(json!({ "asks": asks, "next": next }))
}

pub(super) fn notes(
    control: &RemoteControl,
    account: &str,
    id: &str,
    asked: &Value,
) -> Result<Value, String> {
    let items = store::notes(&store::open(control)?, account, id)?
        .into_iter()
        .map(|note| {
            json!({
                "name": note.name, "kind": note.kind, "text": note.text, "by": note.by,
                "updated_at": note.updated_at,
            })
        })
        .collect();
    let (notes, next) = that_fit(items, after(asked), MOST_BYTES);
    Ok(json!({ "notes": notes, "next": next }))
}

/// How it ended: the coordinator's report, and what the checks said on the joined branch.
pub(super) fn result(control: &RemoteControl, account: &str, id: &str) -> Result<Value, String> {
    let swarm = store::swarm(&store::open(control)?, account, id)?;
    let each = (5_000 / swarm.checks.len().max(1)).max(300);
    Ok(json!({
        "summary": short(&swarm.summary, 4_000),
        "not_checked": short(&swarm.not_checked, 1_000),
        "branch": swarm.branch,
        "checkout": swarm.checkout,
        "checks": swarm.checks.iter().map(|check| json!({
            "command": short(&check.argv.join(" "), 200),
            "state": check.state,
            "output": end_of(&check.output, each),
            "at": check.at,
        })).collect::<Vec<_>>(),
    }))
}

/// The end of an output, where the error is.
fn end_of(text: &str, bytes: usize) -> String {
    let mut start = text.len().saturating_sub(bytes);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

pub(super) fn templates(
    control: &RemoteControl,
    account: &str,
    asked: &Value,
) -> Result<Value, String> {
    let items = setup::all_templates(control, account)?
        .iter()
        .map(|template: &Template| {
            json!({
                "id": template.id,
                "name": template.name,
                "own": !template.id.starts_with("misty-"),
                "setup": setup_json(&template.setup),
                "rules": template.rules.iter().map(|rule| short(rule, 120)).collect::<Vec<_>>(),
                "parts": template.parts.iter().map(|part| json!({
                    "id": part.id, "title": part.title, "depends_on": part.depends_on,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let (templates, next) = that_fit(items, after(asked), MOST_BYTES);
    Ok(json!({ "templates": templates, "next": next }))
}

/// What `swarm_read` answers. The coordinator sees everything, and a part what it needs to work beside the others.
pub(super) fn for_agent(
    control: &Arc<RemoteControl>,
    account: &str,
    id: &str,
    me: &str,
) -> Result<Value, String> {
    let db = store::open(control)?;
    let swarm = store::swarm(&db, account, id)?;
    let parts = store::parts(&db, account, id)?;
    let turns = store::open_turns(&db, account, id)?;
    let coordinates = me == COORDINATOR;
    let each = (24_000 / parts.len().max(1)).clamp(300, 3_000);
    let plan: Vec<Value> = parts
        .iter()
        .map(|part| {
            let mut shown = json!({
                "id": part.id,
                "title": part.title,
                "state": part.state.word(),
                "why": part.why,
                "dependsOn": part.depends_on,
                "files": part.files,
                "branch": part.branch,
                "joined": part.is_in(),
                "report": part.report.as_ref().map(|report| json!({
                    "outcome": report.outcome,
                    "summary": short(&report.summary, each),
                    "notChecked": short(&report.not_checked, 400),
                })),
            });
            if coordinates || part.id == me {
                shown["work"] = json!(short(&part.work, each.max(1_000)));
                shown["checkout"] = json!(part.checkout);
            }
            if coordinates {
                shown["agent"] = json!(part.engine);
                shown["model"] = json!(part.model);
                shown["tokens"] = json!(part.tokens.saturating_sub(part.tokens_before));
                shown["changedFilesOfOthers"] = json!(part.strayed);
            }
            shown
        })
        .collect();
    let questions: Vec<Value> = store::open_questions(&db, account, id)?
        .iter()
        .filter(|question| coordinates || question.part == me)
        .map(|question| {
            json!({
                "questionId": question.id, "from": question.part, "question": question.text,
                "options": question.options, "waitsFor": question.state,
            })
        })
        .collect();
    let taken = run::places_taken(control, &swarm, &parts, &turns);
    let mut answer = json!({
        "title": swarm.title,
        "goal": short(&swarm.goal, 6_000),
        "state": swarm.state.word(),
        "why": swarm.why,
        "you": me,
        "plan": plan,
        "notes": store::notes(&db, account, id)?.iter().map(|note| json!({
            "key": note.name, "noteKind": note.kind, "text": note.text, "by": note.by,
        })).collect::<Vec<_>>(),
        "ownersInstructions": swarm.setup.instructions,
        "questions": questions,
        "branch": swarm.branch,
        "limits": {
            "atOnce": swarm.setup.max_running,
            "workingNow": taken,
            "tokens": swarm.setup.token_limit,
            "tokensUsed": run::tokens_used(&db, account, &swarm, &parts)?,
            "messagesBetweenTwoChats": MOST_ROUNDS,
            "parts": MOST_PARTS,
        },
    });
    if coordinates {
        answer["checkout"] = json!(swarm.checkout);
        answer["checks"] = json!(swarm.checks.iter().map(|check| json!({
            "command": check.argv.join(" "), "state": check.state, "output": end_of(&check.output, 1_500),
        })).collect::<Vec<_>>());
        answer["usageLimits"] = json!(swarm
            .holds
            .iter()
            .filter(|(_, until)| **until > now())
            .map(|(agent, until)| json!({ "agent": agent, "until": until }))
            .collect::<Vec<_>>());
        answer["beingMade"] = json!(lock(&control.build.swarms.jobs)
            .iter()
            .filter(|job| job.contains(id))
            .count());
    }
    Ok(answer)
}

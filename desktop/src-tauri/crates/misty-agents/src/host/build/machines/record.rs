//! How much a chat's computer uses, and recordings of its screen with the steps that were taken in them.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rusqlite::params;
use serde_json::{json, Value};

use super::super::{now, RemoteControl};
use super::store::{self, open, said};
use super::{life, lock, tell, Chat};
use crate::host::remote::remote_control::random_id;

const KEEPS_SAMPLES: i64 = 24 * 60 * 60;
const KEEPS_RECORDINGS: i64 = 60 * 24 * 60 * 60;
/// The computer itself ends a recording after an hour.
const LONGEST: f64 = 60.0 * 60.0;
const MOST_STEPS: usize = 2000;

pub(super) struct Recording {
    name: String,
    label: String,
    started_at: i64,
    began: Instant,
    steps: Vec<(f64, String)>,
}

/// What was measured last, to tell what was used since.
pub(super) struct Sampled {
    at: Instant,
    busy_ns: u64,
    ran_out: u64,
}

/// Writes down how much the computer uses now. Answers whether it ran out of memory since the last time.
pub(super) async fn sample(control: &Arc<RemoteControl>, conversation: &str, chat: &Chat) -> bool {
    let owner = life::owner_of(control, conversation);
    let used = control
        .machines()
        .ask_quietly(&owner, "usage", json!({}), Duration::from_secs(20))
        .await;
    let Ok(used) = used else { return false };
    let next = Sampled {
        at: Instant::now(),
        busy_ns: used["busy_ns"].as_u64().unwrap_or(0),
        ran_out: used["ran_out"].as_u64().unwrap_or(0),
    };
    let ran_out = next.ran_out;
    let cpus = control
        .machines()
        .room_of(&owner)
        .map_or(1.0, |room| f64::from(room.cpus.max(1)));
    let before = lock(&chat.now).sampled.replace(next);
    let cpu = before.as_ref().map_or(0.0, |before| {
        let busy = used["busy_ns"]
            .as_u64()
            .unwrap_or(0)
            .saturating_sub(before.busy_ns);
        let time = before.at.elapsed().as_secs_f64().max(0.001);
        (Duration::from_nanos(busy).as_secs_f64() / time / cpus).clamp(0.0, 1.0)
    });
    let mib = |name: &str| {
        i64::try_from(used[name].as_u64().unwrap_or(0) / (1024 * 1024)).unwrap_or(i64::MAX)
    };
    let kept = open(control).and_then(|(db, account)| {
        db.execute(
            "INSERT OR REPLACE INTO build_machine_samples (account, conversation, at, cpu, memory_mib, disk_mib)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![account, conversation, now(), cpu, mib("memory_bytes"), mib("disk_bytes")],
        )
        .map_err(said)?;
        db.execute(
            "DELETE FROM build_machine_samples WHERE at < ?1",
            params![now() - KEEPS_SAMPLES],
        )
        .map(drop)
        .map_err(said)
    });
    if let Err(why) = kept {
        tracing::warn!(%why, "how much a chat's computer uses couldn't be written down");
    }
    ran_out > before.map_or(0, |before| before.ran_out)
}

pub(super) fn usage(
    control: &RemoteControl,
    conversation: &str,
    since: Option<i64>,
) -> Result<Value, String> {
    // Times may come in milliseconds, as windows have them.
    let since = since.map_or(0, |since| {
        if since > 100_000_000_000 {
            since / 1000
        } else {
            since
        }
    });
    let samples: Vec<Value> = {
        let (db, account) = open(control)?;
        let mut found = db
            .prepare(
                "SELECT at, cpu, memory_mib, disk_mib FROM build_machine_samples
                 WHERE account = ?1 AND conversation = ?2 AND at > ?3 ORDER BY at",
            )
            .map_err(said)?;
        let rows = found
            .query_map(params![account, conversation, since], |row| {
                Ok(json!({
                    "at": row.get::<_, i64>(0)?, "cpu": row.get::<_, f64>(1)?,
                    "memory_mib": row.get::<_, i64>(2)?, "disk_mib": row.get::<_, i64>(3)?,
                }))
            })
            .map_err(said)?;
        rows.collect::<Result<_, _>>().map_err(said)?
    };
    let size = store::kept(control, conversation)?.map_or(store::Size::USUAL, |chat| chat.size);
    let room = control
        .machines()
        .room_of(&life::owner_of(control, conversation))
        .unwrap_or_else(|| size.room());
    Ok(json!({
        "samples": samples, "cpus": room.cpus, "memory_mib": room.memory_mib, "disk_mib": room.disk_mib,
    }))
}

/// Writes a step into the recording that runs now.
pub(super) fn note(chat: &Chat, label: &str) {
    if let Some(recording) = lock(&chat.now).recording.as_mut() {
        let at = recording.began.elapsed().as_secs_f64();
        let label: String = label.split_whitespace().collect::<Vec<_>>().join(" ");
        if at <= LONGEST && recording.steps.len() < MOST_STEPS && !label.is_empty() {
            recording
                .steps
                .push((at, label.chars().take(120).collect()));
        }
    }
}

pub(super) async fn record(
    control: &Arc<RemoteControl>,
    conversation: &str,
    asked: &Value,
) -> Result<Value, String> {
    life::here(control, conversation)?;
    if asked["on"] == json!(true) {
        begin(
            control,
            conversation,
            asked["label"].as_str().unwrap_or_default(),
        )
        .await?;
    } else {
        finish(control, conversation).await?;
    }
    recordings(control, conversation)
}

async fn begin(
    control: &Arc<RemoteControl>,
    conversation: &str,
    label: &str,
) -> Result<(), String> {
    let chat = control.build.machines.chat(conversation);
    if lock(&chat.now).recording.is_some() {
        return Ok(());
    }
    let ready = life::ready(control, conversation).await?;
    let used = life::turn_on(control, conversation, &ready).await?;
    let name: String = random_id("r")
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(40)
        .collect();
    used.ask("record", json!({ "name": name }), Duration::from_secs(30))
        .await
        .map_err(|why| life::for_chat(&why.message))?;
    let label = label.trim();
    lock(&chat.now).recording = Some(Recording {
        name,
        label: if label.is_empty() {
            "Recording".to_owned()
        } else {
            label.chars().take(100).collect()
        },
        started_at: now(),
        began: Instant::now(),
        steps: Vec::new(),
    });
    control.machines().holds(&ready.owner, true);
    tell(control, conversation);
    Ok(())
}

/// Ends the recording that runs, if one does. Its video is kept in the one folder that videos are played from.
async fn finish(control: &Arc<RemoteControl>, conversation: &str) -> Result<(), String> {
    let chat = control.build.machines.chat(conversation);
    let Some(recording) = lock(&chat.now).recording.take() else {
        return Ok(());
    };
    let machines = control.machines();
    let path = machines
        .recordings()
        .map_err(|why| life::for_chat(&why.message))?
        .join(format!("{}.webm", recording.name));
    let seconds = recording.began.elapsed().as_secs_f64().min(LONGEST);
    let owner = life::owner_of(control, conversation);
    let with = json!({ "name": recording.name, "to": path.to_string_lossy() });
    let ended = machines
        .ask_quietly(&owner, "record", with, Duration::from_secs(300))
        .await;
    machines.holds(&owner, super::work::is_working(&chat));
    tell(control, conversation);
    ended.map_err(|why| life::for_chat(&why.message))?;
    let steps: Vec<Value> = recording
        .steps
        .iter()
        .map(|(at, label)| json!({ "at_seconds": at, "label": label }))
        .collect();
    let (db, account) = open(control)?;
    db.execute(
        "INSERT INTO build_machine_recordings (account, conversation, id, label, started_at, seconds, steps, path)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            account,
            conversation,
            recording.name,
            recording.label,
            recording.started_at,
            seconds,
            serde_json::to_string(&steps).map_err(said)?,
            path.to_string_lossy()
        ],
    )
    .map(drop)
    .map_err(said)
}

/// Before the computer turns off.
pub(super) async fn end(control: &Arc<RemoteControl>, conversation: &str) {
    if let Err(why) = finish(control, conversation).await {
        tracing::warn!(%why, "a recording of a chat's computer was lost");
    }
}

pub(super) fn recordings(control: &RemoteControl, conversation: &str) -> Result<Value, String> {
    let (db, account) = open(control)?;
    let mut found = db
        .prepare(
            "SELECT id, label, started_at, seconds, steps, path FROM build_machine_recordings
             WHERE account = ?1 AND conversation = ?2 ORDER BY started_at DESC",
        )
        .map_err(said)?;
    let rows = found
        .query_map(params![account, conversation], |row| {
            let steps: Value =
                serde_json::from_str(&row.get::<_, String>(4)?).unwrap_or_else(|_| json!([]));
            Ok(json!({
                "id": row.get::<_, String>(0)?, "label": row.get::<_, String>(1)?,
                "started_at": row.get::<_, i64>(2)?, "seconds": row.get::<_, f64>(3)?,
                "steps": steps, "path": row.get::<_, String>(5)?,
            }))
        })
        .map_err(said)?;
    let recordings: Vec<Value> = rows.collect::<Result<_, _>>().map_err(said)?;
    Ok(json!({ "recordings": recordings }))
}

/// Recordings are for looking at soon after. Old ones are removed, or they would fill the disk.
#[allow(
    clippy::disallowed_methods,
    reason = "removes videos Misty itself wrote into its own folder"
)]
pub(super) fn forget_old(control: &RemoteControl) {
    let until = now() - KEEPS_RECORDINGS;
    let forgot = open(control).and_then(|(db, account)| {
        let mut found = db
            .prepare("SELECT id, path FROM build_machine_recordings WHERE account = ?1 AND started_at < ?2")
            .map_err(said)?;
        let old: Vec<(String, String)> = found
            .query_map(params![account, until], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(said)?
            .collect::<Result<_, _>>()
            .map_err(said)?;
        for (id, path) in old {
            let gone = std::fs::remove_file(Path::new(&path));
            if gone.is_err_and(|error| error.kind() != std::io::ErrorKind::NotFound) {
                continue;
            }
            db.execute(
                "DELETE FROM build_machine_recordings WHERE account = ?1 AND id = ?2",
                params![account, id],
            )
            .map_err(said)?;
        }
        Ok(())
    });
    if let Err(why) = forgot {
        tracing::warn!(%why, "old recordings couldn't be removed");
    }
}

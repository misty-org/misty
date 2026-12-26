//! What a Bot's job, and a chat started from another device, begin with from the owner's memory. It is marked
//! reference data in the first message and never part of the instructions. An open-web research Bot starts without
//! it, and when it can't be loaded the job says so instead of carrying on without it.

use serde_json::json;

use crate::realtime::Realtime;

/// `spaces` narrows it to the Spaces on a Bot's card. Without a card everything the owner can read counts.
pub(crate) async fn fetch(
    realtime: &Realtime,
    session: &str,
    asked: &str,
    spaces: Option<&[String]>,
) -> Result<Option<String>, String> {
    let mut body = json!({ "session_id": session, "asked": asked });
    if let Some(spaces) = spaces {
        body["space_ids"] = json!(spaces);
    }
    let brief = realtime
        .call("/me/memory-brief", body)
        .await
        .map_err(|why| {
            format!("Could not load Misty memory for this run ({why}). Check your connection and try again.")
        })?;
    Ok(engine::memory_brief::render(&brief))
}

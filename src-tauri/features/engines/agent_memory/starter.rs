use database::store::Store;
use serde_json::json;

use super::{files_of, index, safe_id, topics, write, Place};

const PROJECT_STARTER: (&str, &str, &str) = (
    "How we work",
    "How this team's agents share work, ask first, write and work together",
    "## Artifacts\n\n\
- Upload an output to the Project's artifacts only when a person asks for it.\n\
- Name files by what they are, in plain words (Q3 sales report.pdf, not final_v2.pdf), and keep the name when \
uploading a new version.\n\
- Upload a new version of an artifact rather than a copy of it.\n\
\n\
## Asking first\n\n\
- Ask before anything that costs money, reaches people outside the team, or can't be undone.\n\
- Ask when a request could mean two quite different things, rather than guessing.\n\
\n\
## Format and tone\n\n\
- Write documents in Markdown unless a person asks for another format; make PDFs, slides or sheets when they \
are asked for.\n\
- Write plainly and briefly, in the language the person writes in.\n\
\n\
## Working together\n\n\
- Before starting work another agent in this Project may already be doing, check the mailbox and ask it.\n\
- When handing work on, send the other agent a note saying what is done, what is left and where the files are.",
);

const AGENT_STARTER: (&str, &str, &str) = (
    "Working together",
    "How this person likes to work, and what is under way",
    "## Preferences\n\nNot written down yet.\n\n## Under way\n\nNot written down yet.",
);

pub(crate) async fn start(store: Store, project: &str, agent: &str, by: &str) -> Result<bool, String> {
    if !safe_id(project) || !(agent.is_empty() || safe_id(agent)) {
        return Err("That memory isn't available.".into());
    }
    let by = topics::one_line(by, 80);
    let place = Place {
        project: project.to_string(),
        space: String::new(),
        agent: agent.to_string(),
        by: if by.is_empty() { "Someone".into() } else { by },
        run: String::new(),
        person: crate::server_api::active()?.account().to_owned(),
        conversation: String::new(),
    };
    if !files_of(&place).await?.is_empty() {
        return Ok(false);
    }
    let (title, hook, body) = if place.is_project() {
        PROJECT_STARTER
    } else {
        AGENT_STARTER
    };
    write(&place, &json!({ "title": title, "hook": hook, "body": body })).await?;
    index::refresh_soon(store, &place.project, &place.agent);
    Ok(true)
}

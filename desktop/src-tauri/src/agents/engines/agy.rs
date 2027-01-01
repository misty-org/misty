//! Antigravity CLI (`agy`) over the Agent Client Protocol: `agy acp`, on the engine layer's ACP
//! adapter (`engine/src/acp`). Print mode (`agy -p`) can't ask anyone
//! anything: it refuses every tool that needs approval and its model is told nobody will answer a
//! question. Over ACP each permission ask comes back as `session/request_permission`, which
//! Misty's gate answers, and the `ask_question` tool comes back as an `elicitation/create` form,
//! which becomes a question card.
//!
//! Checked against agy 1.5.9: `initialize` lists `promptCapabilities.image`, `loadSession` and
//! `sessionCapabilities.resume`, and asks for no sign-in of its own (it reads the Google account
//! the CLI is signed in with). `session/new` lists the models `agy models` prints, the modes
//! `default`, `accept-edits`, `auto` and `plan`, and a `thought_level` option for the Gemini
//! models; the session id is the conversation id Antigravity keeps its history under.

#[cfg(test)]
pub(crate) use misty_agents::starts::agy::*;

#[cfg(test)]
#[path = "agy_tests.rs"]
mod tests;

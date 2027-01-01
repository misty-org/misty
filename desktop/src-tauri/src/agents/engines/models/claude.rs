//! Claude's catalog comes from the CLI's own configuration, not the app's
//! provider channels: `claude --model` resolves the built-in aliases the
//! /model menu lists, and the CLI's configured default lives in
//! ~/.claude/settings.json (settings.local.json overrides it). The concrete
//! model id each alias resolves to is read from the registry the CLI embeds
//! in its own binary, so the picker names the real model instead of the
//! bare family name. No relay probe: the /model menu is built into the CLI
//! binary, so a channel's /v1/models would list ids the CLI never offers.

#[cfg(test)]
pub(crate) use misty_agents::starts::models::claude::*;

// Bundled fallback defaults for the model list. Used when the installed Claude Code CLI binary
// format does not match the embedded string scraper.

#[cfg(test)]
#[path = "claude_tests.rs"]
mod tests;

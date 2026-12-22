// Copied from Herdr (https://github.com/herdrdev/herdr, src/terminal/mod.rs, commit fc0f99a5),
// licensed under the Apache License, Version 2.0. Changed by Misty: the runtime, its registry and the pane they wrap are the TUI's and are cut; the title module is open to the host's terminals. See NOTICE.

mod history_read;
mod id;
pub mod state;
pub(crate) mod title;

pub(crate) use history_read::{merge_scrolled_up, snapshot_text, ScreenSnapshot, UpwardMerge};
pub use id::TerminalId;
pub use state::{
    AgentMetadataReport, EffectivePresentation, EffectiveStateChange, TerminalState,
    TerminalStateMutation,
};
pub(crate) use title::stripped_terminal_title;

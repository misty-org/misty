// Parts copied from Herdr (https://github.com/herdrdev/herdr, src/pane.rs and src/pane/terminal.rs, commit fc0f99a5):
// the types the copied terminal modules share with Herdr's panes, licensed under the Apache License, Version 2.0.
// Changed by Misty: only these types are kept; Herdr's pane runtime is its TUI's. See NOTICE.

use std::time::Instant;

pub(crate) type ProgramStatusReport = (Instant, Option<crate::terminal::detect::ProgramStatus>);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct TerminalReadSnapshot {
    pub text: String,
    pub truncated: bool,
}

pub(crate) const WINDOWS_POWERSHELL_SHELL_INTEGRATION_COMMAND: &str = r"if ($null -eq $global:__MistyOriginalPrompt) { $global:__MistyOriginalPrompt = $function:prompt; function global:prompt { $out = @(& $global:__MistyOriginalPrompt) -join ' '; $loc = $ExecutionContext.SessionState.Path.CurrentLocation; if ($loc.Provider.Name -eq 'FileSystem') { try { [Environment]::CurrentDirectory = $loc.ProviderPath } catch {}; $esc = [string][char]27; $out += $esc + ']9;9;' + $loc.ProviderPath + $esc + '\' }; $out } }";

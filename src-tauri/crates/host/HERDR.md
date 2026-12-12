# Herdr in Misty's agents host

Misty's agents host (`misty-agents host`) is based on [Herdr](https://github.com/herdrdev/herdr) (Apache-2.0),
copied at commit `fc0f99a5c54e40e60270c4f91c20ebaef03bb924` (2026-12-05, Herdr 0.9.5). Herdr's own server is its
whole TUI, so only its leaf modules are copied, into `herdr/`, and the host's server, protocol and model are
Misty's own (`server.rs`, `peer.rs`, `outbox.rs`, and `crates/protocol`). Every copied file starts with a
header naming its Herdr path and what Misty changed; `NOTICE` credits Herdr. When Herdr is updated, diff each
Herdr path below against its new version and carry the change over.

Also copied, outside this folder:

| Herdr | Misty | What changed |
| --- | --- | --- |
| `src/protocol/wire.rs` (framing and version check) | `src-tauri/crates/protocol/wire.rs` | Misty's frame cap, async framing added |
| `src/session.rs` (`validate_name`) | `src-tauri/crates/protocol/paths.rs` | Misty's session folders and names |
| `src/client/endpoint/supervisor.rs` (`retry_delay`) | `src-tauri/crates/protocol/endpoint.rs` | one endpoint per account, no heartbeat |
| `src/platform/macos/launchd_spawn.rs` (plist escaping, `launchctl`) | `src-tauri/crates/protocol/login_item.rs` | a launch agent of its own that starts at login |
| `src/remote/attach.rs` (the non-interactive SSH options, the multiplexed connection's options), `src/remote.rs` (the hints read from SSH's errors) | `src-tauri/crates/protocol/remote.rs` | the host's own protocol runs over the SSH child's stdio to `misty-agents host bridge` on the other computer; remotes are kept in the host's `remotes.json`; nothing is installed on the other computer; the control socket sits in `/tmp/misty-<uid>` |

`portable-pty` and `ghostty-vt` are not copied: Cargo builds them from Herdr's repository at the same
commit (`src-tauri/Cargo.toml`, `crates/host/Cargo.toml`).

Building `ghostty-vt` needs Zig 0.16.0: `brew install zig@0.16` (keg-only); the build reads `ZIG`, which
`tasks/agents_program.ts` and misty-cli's hooks set to `$(brew --prefix zig@0.16)/bin/zig`. The first
build needs network, for Zig to fetch its packages.

## Substitutions for cut Herdr modules

| Herdr module | Stands in | Why |
| --- | --- | --- |
| `crate::config` | `herdr/config.rs` | Herdr's config is its TUI's settings; the host's folders are its session folder |
| `crate::layout::PaneId` | `herdr/layout.rs` (`PaneId` only) | the layout tree is the TUI's |
| `crate::pane` | `herdr/pane.rs` (`ProgramStatusReport`, `TerminalReadSnapshot`, the PowerShell prompt hook) | Herdr's pane runtime is its TUI's |
| `crate::workspace` | `herdr/workspace.rs` (`WorkspaceGitStatusSnapshot`, `git`) | Herdr's workspaces are its TUI's |
| `crate::pane::terminal::GhosttyPaneCore` | `osc::GhosttyPaneCore` (the fields the theme restore uses) | the same |
| `crate::ghostty` | `ghostty_vt`, re-exported as `herdr::ghostty` | as in Herdr's `main.rs` |
| `HERDR_ENV`, `HERDR_*` variables | `MISTY_HOST`, `MISTY_HOST_*` | Misty's names |
| `assets/sounds/*.mp3` | the operating system's own sounds | the recordings' origin isn't stated in Herdr's repository (brief risk R9) |
| `detect::manifest_update` fetching | none | decision D6: bundled manifests only, never herdr.dev |

## Not copied yet

`src/persist/writer.rs` (the run journal writes each change atomically with `persist::io` instead, and syncs
output every 64 KiB or second as it is written), `src/server/headless/lifecycle.rs` (live handoff's steps are
written for the host in `handoff_flow.rs` with it as the reference), `src/api/{event_hub,wait,subscriptions}.rs`
(the agent API in `api.rs` is Misty's own: JSON lines on `host-api.sock`, per-run tokens, its waits on a
broadcast of run changes), the rest of `src/remote*` (installing Herdr on the other computer, its TUI attach and
endpoint switching) and `src/platform/ssh_agent.rs` (forwarding the SSH agent), and the reference-only
files (`src/terminal/runtime.rs`, `src/pane*.rs`, `src/server/headless/notifications.rs`) that the host's own
terminals, journal and notices are written from.

The host's own terminals (`terminals.rs`) are Misty's, written with Herdr's pane runtime as the reference: a
portable-pty pair per terminal, a reader feeding a `ghostty_vt::Terminal` and a 1 MiB ring, Herdr's detection
(`detect::foreground_job`, `identify_agent_in_job`, `detect_agent_with_osc`) run once output settles, and
bracketed paste as Herdr's `terminal_attach.rs` does it. Herdr's PTY actor (`herdr/pty`) and its terminal
state arbiter (`herdr/terminal/state.rs`) are copied but not used by them yet.

## Copied files

| Herdr | Misty | Kind | What changed |
| --- | --- | :-: | --- |
| `src/pane/agent_detection.rs` | `herdr/agent_detection.rs` | V | its module paths, which sit under the host's herdr module |
| `src/agent_resume.rs` | `herdr/agent_resume.rs` | A | its module paths; the JSON schema derive, which served Herdr's API docs, is dropped |
| `src/pane/background_agent.rs` | `herdr/background_agent.rs` | V | its module paths, which sit under the host's herdr module |
| `src/checksum.rs` | `herdr/checksum.rs` | V | its module paths, which sit under the host's herdr module |
| `-` | `herdr/config.rs` | Misty | stands in for Herdr's `config`: its folders are the host's session folder (tests may point them elsewhere) |
| `tests/fixtures/hermes-installer-process-info-4910.json` | `herdr/detect/fixtures/hermes-installer-process-info-4910.json` | V | moved beside the detection code that reads it; JSON keeps no header |
| `tests/fixtures/hermes-installer-process-info-5068.json` | `herdr/detect/fixtures/hermes-installer-process-info-5068.json` | V | moved beside the detection code that reads it; JSON keeps no header |
| `src/detect/manifest.rs` | `herdr/detect/manifest.rs` | V | its module paths, which sit under the host's herdr module |
| `src/detect/manifest/tests.rs` | `herdr/detect/manifest/tests.rs` | V | its module paths, which sit under the host's herdr module |
| `src/detect/manifest_update.rs` | `herdr/detect/manifest_update.rs` | A | the catalog download from herdr.dev is cut: the host uses only the bundled manifests and local overrides |
| `src/detect/manifests/amp.toml` | `herdr/detect/manifests/amp.toml` | V | only this header |
| `src/detect/manifests/antigravity.toml` | `herdr/detect/manifests/antigravity.toml` | V | only this header |
| `src/detect/manifests/claude.toml` | `herdr/detect/manifests/claude.toml` | V | only this header |
| `src/detect/manifests/cline.toml` | `herdr/detect/manifests/cline.toml` | V | only this header |
| `src/detect/manifests/codex.toml` | `herdr/detect/manifests/codex.toml` | V | only this header |
| `src/detect/manifests/cursor.toml` | `herdr/detect/manifests/cursor.toml` | V | only this header |
| `src/detect/manifests/devin.toml` | `herdr/detect/manifests/devin.toml` | V | only this header |
| `src/detect/manifests/droid.toml` | `herdr/detect/manifests/droid.toml` | V | only this header |
| `src/detect/manifests/gemini.toml` | `herdr/detect/manifests/gemini.toml` | V | only this header |
| `src/detect/manifests/github-copilot.toml` | `herdr/detect/manifests/github-copilot.toml` | V | only this header |
| `src/detect/manifests/grok.toml` | `herdr/detect/manifests/grok.toml` | V | only this header |
| `src/detect/manifests/hermes.toml` | `herdr/detect/manifests/hermes.toml` | V | only this header |
| `src/detect/manifests/kilo.toml` | `herdr/detect/manifests/kilo.toml` | V | only this header |
| `src/detect/manifests/kimi.toml` | `herdr/detect/manifests/kimi.toml` | V | only this header |
| `src/detect/manifests/kiro.toml` | `herdr/detect/manifests/kiro.toml` | V | only this header |
| `src/detect/manifests/letta.toml` | `herdr/detect/manifests/letta.toml` | V | only this header |
| `src/detect/manifests/maki.toml` | `herdr/detect/manifests/maki.toml` | V | only this header |
| `src/detect/manifests/muse.toml` | `herdr/detect/manifests/muse.toml` | V | only this header |
| `src/detect/manifests/opencode.toml` | `herdr/detect/manifests/opencode.toml` | V | only this header |
| `src/detect/manifests/pi.toml` | `herdr/detect/manifests/pi.toml` | V | only this header |
| `src/detect/manifests/qodercli.toml` | `herdr/detect/manifests/qodercli.toml` | V | only this header |
| `src/detect/manifests/qwen.toml` | `herdr/detect/manifests/qwen.toml` | V | only this header |
| `src/detect/mod.rs` | `herdr/detect/mod.rs` | A | its module paths, the agent hint variable is MISTY_HOST_AGENT and its test fixtures sit beside it |
| `src/server/handoff.rs` | `herdr/handoff.rs` | A | only the transport is kept (the import socket, its line protocol, passing descriptors in batches of 64); the manifest and the steps are Misty's (`handoff_flow.rs`) |
| `src/handoff_runtime.rs` | `herdr/handoff_runtime.rs` | A | the TUI's input, keyboard and cell-size state is dropped from a handed-off terminal |
| `src/ipc.rs` | `herdr/ipc.rs` | V | its module paths, which sit under the host's herdr module; one accept loop (`incoming`) over the private listener on both systems |
| `src/layout.rs` | `herdr/layout.rs` | A | only `PaneId` is kept; the layout tree is the TUI's |
| `src/logging.rs` | `herdr/logging.rs` | A | the log is host.log in the host's session folder with four rotated files, filtered by MISTY_HOST_LOG |
| `src/metadata_tokens.rs` | `herdr/metadata_tokens.rs` | V | its module paths, which sit under the host's herdr module |
| `-` | `herdr/mod.rs` | Misty | the copied modules' root, with the lint allowances for copied code and the `MISTY_HOST` variable Herdr kept in `main.rs` |
| `src/noninteractive_process.rs` | `herdr/noninteractive_process.rs` | V | its module paths, which sit under the host's herdr module; every `git` it starts runs with hooks, fsmonitor and the system config off |
| `src/pane/osc.rs` | `herdr/osc.rs` | A | the theme restore works on a small terminal core of its own instead of Herdr's pane; the agent tracker is visible to the host's terminals, which read titles and progress through it |
| `src/pane.rs and src/pane/terminal.rs` | `herdr/pane.rs` | Parts | only these types are kept; Herdr's pane runtime is its TUI's |
| `src/persist/io.rs` | `herdr/persist/io.rs` | A | only the atomic JSON writer and a reader are kept, for the host's own files; Herdr's workspace snapshots are cut |
| `-` | `herdr/persist/mod.rs` | Misty | the persist module's root, holding only `io` |
| `src/platform/client_state.rs` | `herdr/platform/client_state.rs` | V | its module paths, which sit under the host's herdr module |
| `src/platform/fallback.rs` | `herdr/platform/fallback.rs` | V | its module paths, which sit under the host's herdr module |
| `src/platform/macos.rs` | `herdr/platform/macos.rs` | A | its module paths; the clipboard, input source, terminal palette and the osascript and terminal-notifier notices are cut (Misty's notices are its own), and peer lookups are visible to the host |
| `src/platform/macos/bootstrap.rs` | `herdr/platform/macos/bootstrap.rs` | A | the launch context variable is MISTY_HOST_CONTEXT |
| `src/platform/macos/input.rs` | `herdr/platform/macos/input.rs` | V | its module paths, which sit under the host's herdr module |
| `src/platform/macos/launchd_spawn.rs` | `herdr/platform/macos/launchd_spawn.rs` | A | job labels are com.mistysys.desktop.agents-host.spawn.* and the detach variable MISTY_LAUNCHD_DETACH |
| `src/platform/macos/power.rs` | `herdr/platform/macos/power.rs` | V | its module paths, which sit under the host's herdr module |
| `src/platform/macos/shutdown.rs` | `herdr/platform/macos/shutdown.rs` | A | its module paths and test labels name Misty's host |
| `src/platform/mod.rs` | `herdr/platform/mod.rs` | A | its module paths; the TUI's clipboard, input source, terminal size and resize watching and the Linux backend are cut, and the agent hint reads MISTY_HOST_AGENT |
| `src/platform/remote_bridge.rs` | `herdr/platform/remote_bridge.rs` | V | its module paths, which sit under the host's herdr module |
| `src/platform/remote_bridge_tests.rs` | `herdr/platform/remote_bridge_tests.rs` | A | its test names and variables name Misty's host |
| `src/platform/unix_common.rs` | `herdr/platform/unix_common.rs` | A | its module paths; the TUI's terminal size, CLI output, status command and plugin pane helpers are cut |
| `src/platform/windows.rs` | `herdr/platform/windows.rs` | A | its module paths; the clipboard, IME and key encoding, config file writes, status commands and the scrollback editor are cut, with their imports and tests |
| `src/platform/windows/notifications.rs` | `herdr/platform/windows/notifications.rs` | V | its module paths, which sit under the host's herdr module |
| `src/platform/windows/power.rs` | `herdr/platform/windows/power.rs` | V | its module paths, which sit under the host's herdr module |
| `src/pty/actor.rs` | `herdr/pty/actor.rs` | V | its module paths, which sit under the host's herdr module |
| `src/pty/actor/unix.rs` | `herdr/pty/actor/unix.rs` | A | its module paths and thread names; a test of Herdr's pane runtime is cut |
| `src/pty/backend.rs` | `herdr/pty/backend.rs` | A | the Linux backend is cut (Misty has no Linux desktop) |
| `src/pty/backend/unix.rs` | `herdr/pty/backend/unix.rs` | A | the variable a terminal's shell sees is MISTY_HOST |
| `src/pty/fd.rs` | `herdr/pty/fd.rs` | V | its module paths, which sit under the host's herdr module |
| `src/pty/mod.rs` | `herdr/pty/mod.rs` | V | its module paths, which sit under the host's herdr module |
| `src/session.rs` | `herdr/session.rs` | A |  |
| `src/server/shutdown.rs` | `herdr/shutdown.rs` | V | its module paths, which sit under the host's herdr module |
| `src/server/socket_paths.rs` | `herdr/socket_paths.rs` | A | only socket preparation and permissions are kept, with Misty's message |
| `src/sound.rs` | `herdr/sound.rs` | A | plays the operating system's own notification sounds instead of bundled recordings, with on and off passed in |
| `src/terminal/history_read.rs` | `herdr/terminal/history_read.rs` | V | its module paths, which sit under the host's herdr module |
| `src/terminal/id.rs` | `herdr/terminal/id.rs` | V | its module paths, which sit under the host's herdr module |
| `src/terminal/metadata.rs` | `herdr/terminal/metadata.rs` | V | its module paths, which sit under the host's herdr module |
| `src/terminal/mod.rs` | `herdr/terminal/mod.rs` | A | the runtime, its registry and the pane they wrap are the TUI's and are cut; the title module is open to the host's terminals |
| `src/terminal/state.rs` | `herdr/terminal/state.rs` | V | its module paths, which sit under the host's herdr module |
| `src/terminal/title.rs` | `herdr/terminal/title.rs` | V | its module paths, which sit under the host's herdr module |
| `src/terminal_theme.rs` | `herdr/terminal_theme.rs` | V | its module paths, which sit under the host's herdr module |
| `src/thread_spawn.rs` | `herdr/thread_spawn.rs` | V | its module paths, which sit under the host's herdr module |
| `src/workspace.rs` | `herdr/workspace.rs` | Parts | only this type and the path to the Git modules are kept; Herdr's workspaces are its TUI's |
| `src/workspace/git/config.rs` | `herdr/workspace_git/config.rs` | V | its module paths, which sit under the host's herdr module |
| `src/workspace/git/config_tests.rs` | `herdr/workspace_git/config_tests.rs` | V | its module paths, which sit under the host's herdr module |
| `src/workspace/git/discovery.rs` | `herdr/workspace_git/discovery.rs` | V | its module paths, which sit under the host's herdr module |
| `src/workspace/git/mod.rs` | `herdr/workspace_git/mod.rs` | A | its module paths, and the worktree discovery the host's Git requests read is visible to it |
| `src/workspace/git/status.rs` | `herdr/workspace_git/status.rs` | V | its module paths, which sit under the host's herdr module |
| `src/workspace/git/test_support.rs` | `herdr/workspace_git/test_support.rs` | V | its module paths, which sit under the host's herdr module |
| `src/worktree.rs` | `herdr/worktree.rs` | V | its module paths, which sit under the host's herdr module |

## The host's own Git requests

`git.rs` is Misty's: it answers `Worktree(List|Add|Remove)` and `GitInfo` with Herdr's `worktree.rs` command
builders and `workspace_git` discovery, run through the person's own `git`. Names that start with `-`, paths that
aren't full or step out with `..`, removing a repository's own folder or a folder inside a worktree, and two
changes to one checkout at once are refused; a worktree with uncommitted changes is removed only with `force`.
Misty checks every path against the account's linked folders before asking (`host/commands.rs`).

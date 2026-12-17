---
name: herdr
description: "Control Herdr, a terminal multiplexer for coding agents. Use only when the user explicitly mentions Herdr or asks to use Herdr to inspect or control panes, tabs, workspaces, commands, or another agent. Do not use merely because a task could benefit from a background terminal, delegation, or parallel work. Requires HERDR_ENV=1."
---

<!-- Adapted by Misty from Herdr fc0f99a5. See README.md and LICENSE. -->

# Herdr

Herdr organizes terminals into workspaces, tabs, and panes. It recognizes coding agents running inside panes and exposes the current session through a CLI.

## Verify the current pane

Before issuing any control command, check that the user requested Herdr control and that the shell is running inside a Herdr pane. In a POSIX shell, check the inherited runtime marker and executable together.

```bash
test "${HERDR_ENV:-}" = 1 &&
  case "${HERDR_BIN_PATH:-}" in
    /*) test -f "$HERDR_BIN_PATH" && test -x "$HERDR_BIN_PATH" ;;
    *) false ;;
  esac
```

If the check fails, stop and report that the current pane or its executable could not be verified. Do not inspect or control a session from outside Herdr. Never set the runtime marker yourself or substitute another installation from `PATH`.

Misty supplies the path to its bundled `misty-tui` executable. A standalone Herdr pane supplies its own executable through the same variable. Keep the inherited session and socket settings. Use the quoted path below even if a help message shows a short program name. In PowerShell, verify `$env:HERDR_ENV -eq '1'` and an absolute, existing executable file in `$env:HERDR_BIN_PATH` before invoking it with `& $env:HERDR_BIN_PATH --help`.

## Learn the current CLI

Start with the current executable's help.

```bash
"$HERDR_BIN_PATH" --help
```

Then print the relevant command group by running the group without a subcommand:

```bash
"$HERDR_BIN_PATH" agent
"$HERDR_BIN_PATH" pane
"$HERDR_BIN_PATH" workspace
"$HERDR_BIN_PATH" tab
"$HERDR_BIN_PATH" worktree
"$HERDR_BIN_PATH" terminal
"$HERDR_BIN_PATH" notification
"$HERDR_BIN_PATH" integration
"$HERDR_BIN_PATH" session
"$HERDR_BIN_PATH" machine
```

Always supply a command or flag. Running the executable alone launches or attaches the TUI. Do not probe a mutating nested command by omitting arguments. Commands such as `workspace create` are valid with defaults and will execute.

Most control commands return JSON. Read identifiers and state from those responses instead of predicting them.

## Understand layout, panes, and agents

Choose the primitive that matches the job:

- Workspace, tab, and pane topology organize terminal locations.
- Pane commands control raw terminals, shells, tests, servers, input, and output.
- Agent commands control the recognized coding agent currently occupying a pane.

A pane exists whether or not it contains an agent. `agent start` requires an existing available shell pane and never creates, splits, or moves layout. Use pane commands for ordinary processes. Use agent commands when Herdr must validate agent identity or interpret `idle`, `working`, `blocked`, `done`, and `unknown` lifecycle states.

Agent commands accept either a unique live agent name or the pane ID currently hosting that agent. They do not accept terminal IDs or bare agent-kind labels. Names must match `[a-z][a-z0-9_-]{0,31}` and be unique among live agents. A name follows the current pane occupant and is cleared when that agent exits, is released, or is replaced. Suspending an agent with Ctrl+Z and running a non-agent command preserves its identity while the exact process remains alive. This does not preserve the original identity across another recognized agent taking over. A retained identity does not mean the agent is in the foreground; inspect the pane before sending input.

`idle` and `done` normally indicate the agent is ready for input; neither guarantees that an unfamiliar approval dialog was recognized or that a retained agent is in the foreground. The CLI/API uses the server's seen state to distinguish them; explicit focus commands mark the target seen, while reads do not. Each TUI client tracks viewed completions independently, so its Done badge can differ from the CLI or another client's badge. Antigravity and Grok can be idle while background tasks or subagents keep running, so a settled-state wait is not proof those jobs have finished. `blocked` means Herdr recognized an approval or question UI. `unknown` means an agent is present but Herdr cannot classify it confidently; it does not prove completion.

## Use IDs and caller context

Public IDs are opaque stable handles:

- workspace: `w1`
- tab: `w1:t1`
- pane: `w1:p1`

Closed tab and pane IDs are not reused. A pane moved into another workspace receives a new workspace-qualified pane ID. After `pane move`, continue with `.result.move_result.pane.pane_id` or the live agent name. The old value is reported as `.result.move_result.previous_pane_id`; only the moved process's inherited caller context keeps resolving that old ID, so do not use it as a general agent target.

Herdr injects the caller's context into each managed pane:

```bash
printf '%s\n' "$HERDR_WORKSPACE_ID" "$HERDR_TAB_ID" "$HERDR_PANE_ID"
```

Prefer `--current` when a pane command should target the calling pane. An omitted `pane split` target uses the calling pane when `HERDR_PANE_ID` is available, otherwise the focused pane. Other commands may use the UI-focused pane, which can belong to the user or another client.

Discover live state with:

```bash
"$HERDR_BIN_PATH" workspace list
"$HERDR_BIN_PATH" tab list --workspace "$HERDR_WORKSPACE_ID"
"$HERDR_BIN_PATH" pane current --current
"$HERDR_BIN_PATH" pane list --workspace "$HERDR_WORKSPACE_ID"
"$HERDR_BIN_PATH" agent list
```

Creation responses expose the IDs to use next. `workspace create` returns `.result.workspace`, `.result.tab`, and `.result.root_pane`. `tab create` returns `.result.tab` and `.result.root_pane`. `pane split` returns the new pane as `.result.pane`.

IDs and live agent names are scoped to one server. Two saved SSH machines can both have `w1:p1` or an agent named `reviewer`. Selecting a machine in the TUI does not retarget commands running in your pane: without `--machine`, they still use the inherited session and socket context.

### Standalone SSH profiles

Misty uses **Choose computer** for paired devices. Never use SSH as a fallback for failed Misty pairing or authorization. The examples below apply only when the user explicitly requests an existing standalone Herdr SSH profile. Set `MACHINE_ID` to its exact label or ID and `REMOTE_AGENT` to the verified target on that machine. Use the same global prefix for discovery and every later command.

```bash
"$HERDR_BIN_PATH" --machine "${MACHINE_ID:?}" agent list
"$HERDR_BIN_PATH" --machine "${MACHINE_ID:?}" pane list
"$HERDR_BIN_PATH" --machine "${MACHINE_ID:?}" agent prompt "${REMOTE_AGENT:?}" "Reply with your current status." --wait --timeout 120000
```

The selector must be an enabled saved profile ID or a unique, case-sensitive label, not an arbitrary SSH hostname. Commands use that profile's remote session without an open TUI. Do not combine `--machine` with `--session` or `--remote`. Discover IDs on that machine; inherited local IDs and `--current` do not identify remote panes.

Both installations must support machine API forwarding, and the remote server must already be running and API-compatible. Forwarding never installs, starts, or restarts a server and never falls back to Local. Local configuration, session management, installation commands, and interactive attachment are not forwarded. Remote worktree paths must be absolute, `~`, or start with `~/`; plugin link paths must be absolute. A connection failure does not prove a mutation was not applied: inspect remote state before retrying.

`machine list` shows saved profiles. Add `--json` for scripts. Only add, remove, enable, or disable profiles when the user asks. Removing a profile disconnects the client and leaves remote sessions running. Interactive `machine add` can ask the user to select a running session. Noninteractive setup uses the remote default session unless `--remote-session` is supplied. The bundled executable requires an existing compatible installation. Never approve a remote install, upgrade or server replacement on the user's behalf. Inspect a failing profile with `machine status [<label-or-id>] --json`. Leave `machine reconnect` and SSH authentication to the user. Experimental handoff is outside `machine add`.

## Start and coordinate an agent

Default to a sibling pane in the current tab and the current working directory. Do not create a workspace, tab, worktree, or different cwd unless the user explicitly requests that topology or location.

Honor a direction requested by the user. Otherwise inspect the caller pane:

```bash
"$HERDR_BIN_PATH" pane layout --pane "$HERDR_PANE_ID"
```

Split a wide pane to the right and a narrow or tall pane down. Avoid repeated same-direction splits that create unusably narrow columns or short rows. Keep the user's focus in the calling pane and explicitly preserve the caller's working directory:

```bash
"$HERDR_BIN_PATH" pane split --current --direction right --cwd "$PWD" --no-focus
```

Replace `right` with `down` when appropriate. Set `PANE_ID` to the exact new ID from `.result.pane.pane_id`.

An available shell pane must be at its interactive prompt, with the shell itself in the foreground and no foreground command, editor, or agent running. Start a supported agent in that pane with a useful unique name:

```bash
"$HERDR_BIN_PATH" agent start reviewer --kind codex --pane "${PANE_ID:?}"
```

Use the kind requested by the user. Run `"$HERDR_BIN_PATH" agent` to inspect the installed kind list and options. Pass native arguments individually after `--`. The following example takes one argument from `AGENT_ARG`.

```bash
"$HERDR_BIN_PATH" agent start reviewer --kind codex --pane "${PANE_ID:?}" -- "${AGENT_ARG:?}"
```

A successful `agent start` returns only after Herdr detects the expected agent in the same pane and considers it ready for interactive input. If the agent is blocked during startup, the command returns `agent_not_ready` immediately but keeps the name available for `agent read` and `agent send-keys`. Wait until the agent becomes idle before prompting it. Startup defaults to a 30-second timeout.

Submit work through the agent surface:

```bash
"$HERDR_BIN_PATH" agent prompt reviewer "Review the current diff and report only actionable findings." --wait --timeout 120000
```

`agent prompt` honors the pane's live bracketed-paste mode and sends text followed by encoded Enter as one ordered submission. It reports successful submission only after both have been written; that alone does not prove the agent started a turn. For Codex on Windows, Herdr sends a paste boundary before Enter so submission does not depend on prompt size. It rejects an agent already waiting at an approval or question dialog with `agent_blocked` before sending any input. Inspect the blocked UI and ask the user before answering it. For normal agent work, `--wait` is enough: it waits for the first settled `idle`, `done`, or `blocked` state. Do not repeat those defaults with `--until`.

With `--wait`, a prompt sent from a non-working state must produce observed `working` or `blocked` activity. After submission, Herdr waits up to five seconds for that activity; unrelated `idle`, `done`, or session changes do not satisfy this gate. It returns `agent_prompt_stalled` if no activity is observed, or `timeout` if the caller's timeout expires first. The caller timeout includes submission time. Without a timeout, the settled-state wait is indefinite after activity is observed. This wait tracks lifecycle state, not an individual turn; if the agent is already working, completion of the active turn may satisfy it.

Use `--until` only for a state-specific workflow, such as waiting for an already-running agent to request input:

```bash
"$HERDR_BIN_PATH" agent wait reviewer --until blocked --timeout 120000
```

Without `--until`, standalone `agent wait` uses the same settled-state defaults as `agent prompt --wait`.

Use logical keys for interactive agent UI controls:

```bash
"$HERDR_BIN_PATH" agent send-keys reviewer esc
"$HERDR_BIN_PATH" agent send-keys reviewer ctrl+c
```

Herdr validates all keys before writing any bytes. Read the result through the resolved agent:

```bash
"$HERDR_BIN_PATH" agent get reviewer
"$HERDR_BIN_PATH" agent read reviewer --source recent-unwrapped --lines 120
```

If a wait fails or returns `blocked`, inspect `agent get` and `agent read` before deciding what input to send. A timeout or stalled response does not prove the prompt was never delivered; do not blindly submit it again. Use the pane surface only when raw terminal control is intentional.

## Run an ordinary command in another pane

Create a sibling pane with the same geometry rule, preserve the caller's working directory, and keep user focus unchanged:

```bash
"$HERDR_BIN_PATH" pane split --current --direction right --cwd "$PWD" --no-focus
```

Set `PANE_ID` from `.result.pane.pane_id` before running and inspecting the command.

```bash
"$HERDR_BIN_PATH" pane run "${PANE_ID:?}" "just test"
"$HERDR_BIN_PATH" pane wait-output "${PANE_ID:?}" --match "test result" --timeout 120000
"$HERDR_BIN_PATH" pane read "${PANE_ID:?}" --source recent-unwrapped --lines 120
```

`pane run` queues command text and Enter together; success acknowledges admission, not command execution. On macOS, `pane run` and `agent start` reject a command that exceeds the terminal's current canonical line-input limit before queuing it. Wait for the interactive shell prompt before retrying. The check covers this submission, not an earlier incomplete line or a later terminal-mode change. `pane wait-output` searches the selected snapshot immediately, so output that already exists can match. Use `--match <text>` for a literal substring or `--regex <pattern>` for a Rust regular expression. Omitting `--timeout` allows an indefinite wait.

Use the read source that matches the task:

- `visible`: the currently rendered viewport.
- `recent`: recent rendered output, including soft wraps.
- `recent-unwrapped`: recent output with soft wraps joined; prefer it for logs and transcripts.
- `detection`: the plain-text bottom-buffer snapshot used for agent detection.

Use `--format ansi` when colors and terminal styling are evidence. Otherwise use text.

`--lines` asks Herdr for more rows from the pane's available screen and host scrollback. Alternate-screen rows do not enter ordinary host scrollback. For supported idle agents, Herdr can collect application-owned history and restore the viewport afterward, but not every application or response can be recovered this way.

If a larger recent read still does not reveal the completed response, ask the agent to write it as Markdown in a temporary directory and reply only with the file path, then read that file on the same machine. Use this only as a fallback; do not request file output in the initial prompt.

## Safety and coordination rules

- Use `--no-focus` for background work unless the user asked to switch context.
- Use `--current`, an explicit pane ID, or a unique agent name. Do not rely on another client's focused pane.
- Parse IDs from JSON responses. Do not derive them from sidebar order or examples.
- Do not close workspaces, tabs, panes, or sessions you did not create unless the user explicitly asked. Ordinary CLI/API closes do not inherit the TUI's last-pane confirmation. `workspace close --group` closes the primary workspace and its linked worktree workspaces; never add it merely to bypass `workspace_group_close_required`.
- Use `--trust-repository` only after the user has verified the repository. It grants per-request Git trust; it is not a routine retry for a failed worktree command.
- Client and server versions can differ after an update. Check `"$HERDR_BIN_PATH" status` before relying on new server features. A missing method is not permission to stop or upgrade a server.
- Never run `"$HERDR_BIN_PATH" server stop` from an active session unless the user explicitly intends to stop the server and its pane processes.
- Never kill the main Herdr process. Use named test sessions for experiments that need an isolated server.
- CLI server errors are JSON on stderr with exit status 1. CLI syntax errors exit with status 2.

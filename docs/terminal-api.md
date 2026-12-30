# Terminals for scripts and agents

Misty's local agents host (`misty-agents host`) exposes a private Unix-domain JSON-lines socket (`host-api.sock`) and honors OSC 7501 terminal status sequences so coding agents, scripts, and CLI tools can inspect, control, and coordinate terminal panes cleanly.

## Environment & Session Discovery

Inside any run or shell started by Misty, two environment variables are set automatically:

- `MISTY_HOST_API`: absolute path to `host-api.sock`
- `MISTY_HOST_TOKEN`: per-run bearer token scoped to the active account/Space

The `misty` command reads them, so its host methods work only inside a run or shell that Misty started.

## OSC 7501 Status Reporting

Any CLI program or agent running inside a Misty terminal can report its live state directly over stdout using OSC 7501:

### 1. Capability Query

Write:
```
\x1b]7501;?\x07
```
(or ST-terminated `\x1b]7501;?\x1b\\`).

Misty replies on stdin with:
```
\x1b]7501;v=1\x07
```
(matching BEL or ST termination).

### 2. State Reports

Write:
```
\x1b]7501;state=<STATE>[:app=<AGENT>]\x07
```

Supported `<STATE>` values:
- `working`: agent is actively generating or running tools
- `blocked`: agent is waiting for user approval, permission, or input (triggers alert/sound)
- `idle` / `done` / `error`: agent finished its turn (triggers completion alert/sound when transitioning from `working`)
- `clear`: release OSC 7501 authority and fall back to process/screen detection

Optional `app=<AGENT>` names the agent (e.g. `claude`, `codex`, `opencode`, `gemini`, `cursor`, `pi`, `aider`, etc.).

## JSON-Lines Socket API (`host-api.sock`)

Each request is one newline-terminated JSON object:

```json
{"id": 1, "token": "<MISTY_HOST_TOKEN>", "method": "<method>", "params": {}}
```

### Core Terminal & Status Methods

| Method | Params | Description |
| --- | --- | --- |
| `schema` | `{}` | Return machine-readable schema of all methods, events, and OSC 7501 specs |
| `terminal.list` | `{}` | List open terminals with `id`, `folder`, `cwd`, `title`, `custom_label`, `agent`, `state`, `running`, `seq`, `resume_command` |
| `terminal.spawn` | `{"folder", "id?", "cols?", "rows?", "command?"}` | Spawn a new terminal pane |
| `terminal.split` | `{"id", "direction?", "command?"}` | Split an existing terminal in its current `cwd` (`horizontal` \| `vertical`) |
| `terminal.prompt` | `{"id", "text", "submit?"}` | Write input to a terminal (appends `\n` unless `submit: false`) |
| `terminal.read` | `{"id", "lines?"}` | Read trailing lines from Misty's `ghostty-vt` screen & scrollback buffer |
| `terminal.wait` | `{"id", "pattern?", "state?", "lines?", "timeout_ms?"}` | Wait for substring `pattern`, state predicate (`idle` \| `working` \| `blocked` \| `done`), or process exit |
| `terminal.resize` | `{"id", "cols", "rows"}` | Resize a terminal PTY and `ghostty-vt` emulator |
| `terminal.close` | `{"id"}` | Persist crash-safe snapshot and close a terminal |
| `terminal.label` | `{"id", "label?"}` | Set or clear a host-synced custom status label |
| `terminal.resume` | `{"id"}` | Execute the validated `resume_command` recorded for a terminal |
| `status.report` | `{"id", "state", "agent?"}` | Report agent status over RPC: `idle`, `working`, `blocked`, `done` or `clear` |
| `git.info` | `{"path"}` | Describe the repository at a granted path |
| `worktree.list` | `{"repo"}` | List a repository's worktrees |
| `worktree.add` | `{"repo", "path", "branch?", "new_branch?", "base?"}` | Add a worktree inside a writable grant |
| `worktree.remove` | `{"path", "force?"}` | Remove a worktree |
| `notification.show` | `{"title", "body?"}` | Show the person a notice, at most one every ten seconds |
| `events.subscribe` | `{"terminal_id?", "include_output?"}` | Stream newline-delimited events: `terminal.opened`, `terminal.state`, `terminal.output`, `terminal.closed` |

## The `misty` command

`misty <method> [params as JSON]` calls any method above and prints the result as JSON.

```bash
misty schema
misty terminal.list
misty terminal.spawn '{"folder": "/path/to/repo", "command": "claude"}'
misty terminal.split '{"id": "<id>", "direction": "horizontal"}'
misty terminal.prompt '{"id": "<id>", "text": "Run the unit tests"}'
misty terminal.read '{"id": "<id>", "lines": 200}'
misty terminal.wait '{"id": "<id>", "state": "blocked", "timeout_ms": 60000}'
misty status.report '{"id": "<id>", "state": "working", "agent": "claude"}'
misty events.subscribe '{"include_output": false}'
```

The methods are in `desktop/src-tauri/crates/misty-agents/src/host/api.rs`.

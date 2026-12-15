---
name: misty-terminal-host
description: Control Misty terminal panes, report agent status via OSC 7501 (add-herdr-support compatible), subscribe to live terminal events, and manage plugins/agents via Misty's host socket API and CLI.
---

# Misty Terminal Host API & OSC 7501 Guide

Misty's local agents host (`misty-agents host`) exposes a private Unix-domain JSON-lines socket (`host-api.sock`) and honors OSC 7501 terminal status sequences so coding agents, scripts, and CLI tools can inspect, control, and coordinate terminal panes cleanly.

## Environment & Session Discovery

Inside any run or shell started by Misty, two environment variables are set automatically:

- `MISTY_HOST_API`: absolute path to `host-api.sock`
- `MISTY_HOST_TOKEN`: per-run bearer token scoped to the active account/Space

When running `misty terminal` outside a managed run, the CLI automatically searches `${MISTY_DATA_ROOT:-$HOME}/.misty/shared/host/<channel>/<session>/host.json` for the newest active host session (or you can pass `--socket` and `--token` explicitly).

## OSC 7501 Status Reporting (`add-herdr-support` Compatible)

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
| `status.report` | `{"id", "state", "agent?"}` | Report agent status over RPC (equivalent to OSC 7501) |
| `events.subscribe` | `{"terminal_id?", "include_output?"}` | Stream newline-delimited events: `agent.state`, `terminal.opened`, `terminal.state`, `terminal.output`, `terminal.closed` |

### Plugin Methods

- `plugin.list`
- `plugin.install` (`{"source", "name?"}`)
- `plugin.uninstall` (`{"name"}`)
- `plugin.enable` / `plugin.disable` (`{"name"}`)

## CLI Commands (`misty`)

```bash
# Inspect API schema & terminals
misty terminal schema
misty terminal list

# Spawn, split, prompt, read, resize, label, resume, close
misty terminal spawn --folder /path/to/repo --command "claude"
misty terminal split <id> --direction horizontal
misty terminal prompt <id> "Run the unit tests"
misty terminal read <id> --lines 200
misty terminal wait <id> --state blocked --timeout-ms 60000
misty terminal wait <id> --pattern "PASS" --state done
misty terminal label <id> "Tests"
misty terminal status <id> working --agent claude
misty terminal resume <id>
misty terminal resize <id> 120 40
misty terminal close <id>
misty terminal subscribe --no-output

# Manage terminal plugins
misty plugin list
misty plugin install /path/to/plugin-dir
misty plugin install https://github.com/org/my-terminal-plugin.git
misty plugin enable my-plugin
misty plugin disable my-plugin
misty plugin remove my-plugin

# Manage terminal agent manifests
misty agent list
misty agent install ./my-agent.toml
misty agent remove my-agent
```

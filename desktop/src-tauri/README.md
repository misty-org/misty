# The native app

Misty's desktop app in Rust, on Tauri 3 with its own Chromium. Two programs are built from here:

- **`misty-desktop`** (`src/`): the windows, the browser, files, and the commands the pages call.
- **`misty-agents`** (`crates/misty-agents`): the background program that runs agents, Bots, terminals and workflows. It
  keeps working with no window open, and also runs by itself on another computer or a server.

| Path | What lives there |
| --- | --- |
| `src/app` | Start-up, windows, menus, updates, and the list of commands in `handlers/` |
| `src/engines`, `src/config`, `src/agents` | Agent CLIs: starting them, their settings and sign-ins, and what a run may do |
| `src/host` | Starting `misty-agents` and talking to it |
| `src/browser` | Pages of people, agents and Bots |
| `src/files`, `src/sources_app` | The Files page, and storage people connect |
| `src/project`, `src/repository` | Folders, worktrees, git, and issue and pull request services |
| `src/artifacts` | Docs, sheets, slides and whiteboards kept on disk |
| `src/buddy` | Buddy, which sees and works the screen with a cursor of its own, on macOS and Windows |
| `src/voice`, `src/audio` | Dictation, reading aloud and sound capture |
| `src/account`, `src/devices`, `src/permissions` | Signing in, trusted devices, and what the system allows |
| `src/background` | The queue of long jobs, such as copies |
| `src/server_api`, `src/sessions`, `src/settings` | Requests to the server, chats, and settings files |
| `crates/misty-core` | What both programs share: files, git, storage, keys, terminals and messages |
| `crates/misty-cef` | Chromium: its runtime for Tauri, profiles, extensions and the network guard |
| `vm/` | `misty-vm`, the small Linux computers of Bots and Build chats. A workspace of its own |
| `permissions/`, `capabilities/` | Which window may call which command |
| `../../packaging/` | Signing, entitlements and installers |

## Before you change it

- A new command needs its handler, `permissions/app_commands.in` and `permissions/actions/actions.toml`. The steps are in
  [CONTRIBUTING.md](../../CONTRIBUTING.md).
- Commands come from the pages, so check every path, id and argument again here. [SECURITY.md](../../SECURITY.md)
  has the rules.
- Code that runs agents belongs in `misty-agents`, not in the app, or it stops when the window closes.
- Clippy forbids starting programs and opening files in ways that skip Misty's checks; `clippy.toml` says what to use.

[AGENTS.md](../../AGENTS.md#terminals-for-scripts-and-agents) describes the socket and `misty` command that programs in a Misty
terminal can use.

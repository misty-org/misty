# Security

## Reporting a vulnerability

Please report security problems privately, never in a public issue, pull request or Discord
channel. Email **security@mistysys.com** or use GitHub's private vulnerability reporting on this
repository (Security › Report a vulnerability).

Include what you found, the steps to reproduce it, the version or commit you tested, and the
impact you expect. We will acknowledge the report and keep you informed until it is fixed. Please
give us a reasonable time to ship a fix before you disclose it.

## Scope

In scope: the desktop app (`desktop/src/`, `desktop/src-tauri/`) and the server
([misty-server](https://github.com/misty-org/misty-server)), including sign-in, agent permissions,
keys kept on the device and the browser's handling of untrusted pages.

Out of scope: findings that need an already compromised device or account, social engineering,
and denial of service through volume alone.

## Security architecture invariants

Contributors working on `misty` must preserve these core boundaries:

- **Agents run on the user's computers:** Engines run under the user's own sign-in, on this computer, a paired one or one reached over SSH. Misty's server never holds model API keys.
- **The server can read content:** Misty does not encrypt messages, transcripts or memory itself. Sign-in, owner checks, Space checks and HTTPS protect them.
- **Conversations are synced without secrets:** A computer uploads its agent conversations to the owner's account so the owner's other devices can read them. Before a turn leaves the computer, `sessions/clean_turn.rs` removes known secret formats and paths outside the workspace, and shortens command output. Terminal contents and engine sign-ins are never uploaded, and only the owner can read what is.
- **Messages from other devices are signed:** A message for a computer waits on the server until that computer takes it, and it never moves to another one. The sending device signs its text, settings and the hash of every attached file. The host checks the signature, the pinned device key and two-factor authentication before anything runs, never allows more than `accept_edits`, and remembers what it ran so nothing runs twice.
- **A computer's own requests:** The app asks the host on the same computer through the server too, such as when it sends a Bot a message. These work while remote control is off, and only with the key the app signed in with, which the app tells its host over their local socket. That key never counts for a Bot's card or an approval.
- **Device-bound sessions:** Auth sessions use device-bound proof-of-possession keys stored in the platform keychain. Never log tokens, cookies, or private keys.
- **Strict Tauri 2 command ACLs:** Every `#[tauri::command]` must be allowlisted in `desktop/src-tauri/permissions/app_commands.in` and `desktop/src-tauri/permissions/actions/actions.toml` (enforced by `build.rs` and `app_command_policy`). Browser pages (`misty-browser-*`) can call no app commands.
- **Host sandbox & safe subprocesses:** Agents operate only inside user-granted folders/worktrees with explicit approval cards for privileged actions. Subprocesses (`git`, `gh`, `glab`) use argument arrays with `GIT_TERMINAL_PROMPT=0` and reject leading-dash flags or path traversal (`..`); never use shell interpolation.
- **Agents a Bot starts:** A Bot can start other agents for parts of its job (`host/bot_helpers.rs`). The owner approves the exact tasks every time, and no permission mode or saved approval skips that. The agents work only in a folder that is on the Bot's signed card and linked in Misty on that computer. Only Claude Code, Codex and Grok can be started, each held in its own sandbox (`helper_run` in `engine/bot_lockdown.rs`): edits in the folder and sandboxed commands need no further answer, and anything else they ask for is one more signed question to the owner. Grok's sandbox doesn't limit the internet on macOS, so Grok still asks before commands it doesn't find harmless. They stop when the Bot's turn ends or is stopped.
- **What engines are kept out of:** Every engine is told, each time it opens, about the folders closed to its agent, other chats, other browsers' profiles and Misty's own data (`engines/kept_out.rs`). Claude Code and Codex are also held by their sandbox. An engine that can't be kept out of a closed folder doesn't start where it could reach it. Programs an agent runs can still read the person's keys for other tools (`~/.ssh`, `~/.aws`), which git and cloud tools need; Files' own tools can't.
- **Taking a folder back:** It ends the agent's runs and copies, since an engine keeps the folders it was opened with.
- **Screen control never reaches Misty:** An agent's clicks and keys are refused on Misty's own windows, where the owner answers what agents may do (`buddy/own_windows.rs`).
- **Personal vs. Space isolation:** Personal folders, private memory, and private threads never broadcast to shared Spaces; Space permissions are enforced server-side in `misty-server`.

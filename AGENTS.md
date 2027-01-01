> **READ ONLY — do not edit unless explicitly asked.**

# Working on Misty

> **Priority:** Read [../ARCHITECTURE.md](../ARCHITECTURE.md) first. No new features until Discovery, Syncing, and Running are cleaned up.

Desktop and phone apps only (no web app). See [CONTRIBUTING.md](CONTRIBUTING.md) for setup/commands, [DESIGN.md](DESIGN.md) for UI rules, and [SECURITY.md](SECURITY.md) for security boundaries. Shared UI lives in `../misty-ui` (`@misty-ui/desktop`); the server is `misty-server`.

## Read before changing

| Area | File |
| --- | --- |
| UI / layout / tokens | [DESIGN.md](DESIGN.md) |
| Auth, commands, tools, browser, Spaces | [SECURITY.md](SECURITY.md) |
| Native app | [desktop/src-tauri/README.md](desktop/src-tauri/README.md) |
| Shared packages & office engines | [packages/README.md](packages/README.md) |
| Phone app | [mobile/README.md](mobile/README.md) |

## Working rules

- Compose screens from `@misty-ui/desktop`; add missing primitives in `../misty-ui`, not here.
- Extend existing code, keep files focused, leave no dead code.
- New Tauri commands must be registered in 3 places (see [CONTRIBUTING.md](CONTRIBUTING.md)).
- Keep upstream/borrowed project names in [NOTICE](NOTICE) and original copyright lines only.
- Never commit secrets, real session captures, or build outputs. Use Conventional Commits.

## Product rules

- **One Space at a time.** Bottom-rail switcher sets Space for Tasks, Social, and Library. Build, Bots, Automations, Browser, Files, and Calendar are personal across Spaces. No personal Space.
- **One owner per run.** Nobody approves, stops, or steers another person's agent (exceptions: shared workspaces where anyone may cancel, and owner-shared VM Build chats).
- **One queue per computer.** Every thread turn enters the host computer's queue (`tickets` in `misty.db`). Don't add another way to start a turn. Switching agents continues each CLI's own session with only what it missed.
- **No silent fallback.** Offline computer = work waits there (Bot is read-only). Never move work automatically.
- **Local agents only.** Server runs no agents and stores no model keys; phones never run CLIs; sign-ins never sync.
- **Private by default.** Sharing a page, task, or memory never shares its source chat.
- **One rule set for agents.** Server-generated permissions doc per page; stricter rule wins; enforced on every call.
- **Shared workspaces.** Messages run only on sender's computer, one turn at a time, pushed to the shared branch (never `main`, never forced).
- **Build is `Folder → Threads`.** Local checkout or `.worktrees/<branch>`. Edits write to disk with in-place Keep/Undo.
- **Bots.** One endless chat, one confirmed computer, one job at a time, configured by talking to it, powers gated by signed card.
- **Automations.** Local workflows on the computer that created them; nothing outside can reach in.
- **Settings vs Hub.** `Settings` = appearance, behavior, account. `Hub` = Extensions, Agents, Devices, Storage, Git, Server, Health.
- **Memory has no page.** Tools + chat `Memory` window only; background refresh is `PAUSED`.
- **Auto-save.** Prefer Undo over Save/Cancel.

## Removed on purpose (do not restore)

- DMs outside a Space, cross-Space page, separate Chats page
- External app control / SDK, plugins, OAuth connectors, webhooks, public addresses (Skills, MCP, Chrome extensions stay)
- Content encryption (HTTPS, password hashing, token/key protection stay)
- Bot creation form, Space-owned server automations, TUI-only agent starts
- Editor page (language servers, inline AI edits, blame, rebase)
- System-webview browser, cloud VMs, public pages, personal library
- Old workspace list (replaced by `Folder → Threads`)

## Embedded browser (CEF)

One Chromium runtime per process (`desktop/src-tauri/crates/misty-cef`). Personal tabs use Chrome-style Views; agent pages are ephemeral in-memory (Bots keep sealed per-Bot sign-ins).

- Sandbox is required on all OSes; refuse to start unsandboxed.
- Only the runtime calls `cef::initialize()` / `cef::shutdown()`. Never pass raw `--disable-features`; use `Cef::disable_features`.
- macOS helpers are named `misty-desktop Helper*` and run `misty_cef::run_cef_helper_process_with_hook`.
- Close Chrome-style pages via their Views window (skip while fullscreen).
- Wait for `on_request_context_initialized` before opening a page in a profile.
- Keep `app::watch_stray_windows` in the default client factory.

## Terminals for scripts and agents

`misty-agents host` exposes `host-api.sock` (Unix JSON-lines) and honors OSC 7501 status sequences. Inside Misty-started runs/shells, `MISTY_HOST_API` and `MISTY_HOST_TOKEN` are set automatically.

- **OSC 7501 query:** `\x1b]7501;?\x07` → replies `\x1b]7501;v=1\x07`.
- **OSC 7501 report:** `\x1b]7501;state=<working|blocked|idle|done|error|clear>[:app=<agent>]\x07`.
- **CLI:** `misty <method> [json-params]` (request format: `{"id": 1, "token": "<MISTY_HOST_TOKEN>", "method": "...", "params": {}}`).
- **Methods** (`desktop/src-tauri/crates/misty-agents/src/host/api.rs`): `schema`, `terminal.list`, `terminal.spawn`, `terminal.split`, `terminal.prompt`, `terminal.read`, `terminal.wait`, `terminal.resize`, `terminal.close`, `terminal.label`, `terminal.resume`, `status.report`, `git.info`, `worktree.list`, `worktree.add`, `worktree.remove`, `notification.show`, `events.subscribe`.

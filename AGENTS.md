# Working on Misty

For coding agents and the people who run them. [CONTRIBUTING.md](CONTRIBUTING.md) has setup, commands and checks. If the
person you work for has their own rules, such as when to test or commit, theirs come first.

Misty is a workspace where people and agents use the same browser, documents, tasks and calendar. It is a desktop app and
a phone app; there is no web app.

## Read before you change something

| You are changing | Read |
| --- | --- |
| Anything at all | [The system map](docs/system-map.svg) |
| Anything people see | [docs/design/DESIGN.md](docs/design/DESIGN.md) and the checked [UI rules](docs/design/rules.md) |
| Sign-in, commands, agent tools, browser pages or Spaces | [docs/security.md](docs/security.md) |
| The native app | [desktop/src-tauri/README.md](desktop/src-tauri/README.md) |
| Shared packages and the office engines | [packages/README.md](packages/README.md) |
| The phone app | [mobile/README.md](mobile/README.md) |

Shared UI comes from [`misty-ui`](https://github.com/misty-org/misty-ui) (`@misty/ui`), checked out beside this folder. The
server is [`misty-server`](https://github.com/misty-org/misty-server).

## How to work here

- Build screens from `@misty/ui`. If a component is missing, add it there, not here.
- Keep files focused, extend what exists before making something new, and leave no dead code behind.
- Every new Tauri command goes in three places, or the app refuses it at run time. See CONTRIBUTING.md.
- Other projects' names appear only in [NOTICE](NOTICE) and original copyright lines. A test checks this. When you adapt
  code from elsewhere, credit it in NOTICE and keep its copyright line.
- Never commit a secret, a recorded session with real data, or a build output.
- Use [Conventional Commits](https://www.conventionalcommits.org).

## Product rules

These are decisions, not gaps. Open an issue before you work against one.

- **One Space at a time.** The switcher at the bottom of the navbar sets the Space for Tasks, Social and Library together.
  No page has a switcher of its own. Build, Bots, Automations, Browser, Files and Calendar are personal and stay the same
  in every Space. Every Space is shared; there is no personal Space.
- **One owner per run.** Nobody can approve, stop or steer another person's agent. The exceptions are shared workspaces,
  where anyone may cancel a run, and a Build chat in its own VM that its owner opened to chosen people.
- **One queue per computer.** Everything an agent does in a thread is an entry in the queue of the computer that runs it,
  whether a person, another agent, a goal or a limit started it. Windows only show it. Don't add a second way to start a
  turn. Switching agents in a thread continues each agent's own session and tells it only what it missed.
- **No silent fallback.** If the chosen computer is offline, the work waits there. Misty never moves it to another one.
- **Agents run on people's own computers.** The server runs no agents and holds no model keys, and a phone never runs an
  agent CLI. No sign-in is ever synced.
- **Private by default.** Sharing a page, task or memory never shares the conversation it came from.
- **One set of rules for agents.** Each page has a permissions document, written by the server from the real switches and
  enforced on every call. The stricter one wins. Agents, agents beside a page and Bots get the same tools the same way.
- **Shared workspaces are the one place people work in the same agent chat.** A message runs only on its sender's own
  computer. One turn runs at a time, and each ends in a commit on the shared branch, never on the main one.
- **Build is `Folder → Threads`.** A thread is one agent chat, in the folder's own checkout or in a git worktree under
  `.worktrees/`. An agent's edits go to disk right away and can be kept or undone in place.
- **A Bot has one chat that never ends,** one computer its owner picked, and one job at a time. It is made and changed by
  talking to it. Its powers count only when its card is signed by the owner's device.
- **Workflows are the person's own.** They live and run on the computer they were made on. Nothing outside can reach in.
- **Settings stays lean.** It holds how Misty looks and behaves, and the account. Whatever a person sets up for their
  agents and computers is in `Hub`: extensions, agents, devices, storage, Git, the server and health.
- **Memory has no page.** Agents recall and remember through their tools, and a chat's `Memory` window shows its notes.
  Learning in the background is switched off on purpose (`PAUSED` in `memory_refresh.rs`).
- **Changes save themselves.** Offer Undo rather than Save and Cancel.

## Removed on purpose

Don't bring these back to fix a test or a broken reference. Remove the reference.

- Direct messages outside a Space, a page over all Spaces, and a separate Chats page
- Outside apps controlling Misty, an SDK for them, plugins, OAuth connectors, webhooks and public addresses. Skills, MCP
  servers and Chrome extensions stay
- Encryption of content. HTTPS and the protection of passwords, tokens and keys stay
- A form on the desktop for making a Bot, and Automations that belong to a Space
- Agents started as a terminal program from a workspace. An agent starts as a chat; the ordinary terminal stays
- The Editor page, with its language servers, inline AI edits, blame and rebase
- The system webview as a browser, cloud VMs, public pages and the personal library
- The old workspace page and its list, replaced by `Folder → Threads`

## The embedded browser

The desktop shell and web pages share one Chromium (CEF) runtime per process, in
`desktop/src-tauri/crates/misty-cef`. People's own tabs are Chrome-style views with their profile and extensions. Agents'
pages are apart, in memory only, except that each Bot keeps its own sealed sign-ins.

- Chromium's sandbox is required on every system. Misty refuses to open a browser without it.
- Only the runtime calls `cef::initialize()` and `cef::shutdown()`. Never pass a raw `--disable-features`; use
  `Cef::disable_features`, which merges.
- On macOS the helper programs are named after the program (`misty-desktop Helper`), and run
  `misty_cef::run_cef_helper_process_with_hook`.
- Close a Chrome-style page through its Views window, and leave that window alone while the page is full screen.
- Wait for `on_request_context_initialized` before opening a page in a profile.
- Keep `app::watch_stray_windows` in the default client factory, so a tab an extension opens becomes a Misty tab.

<!-- READ ONLY — do not edit unless explicitly asked. -->
<p align="center">
  <img src="desktop/src/shared/assets/branding/misty-icon.png" alt="" width="128" />
</p>

<h1 align="center">misty</h1>

<p align="center">
  <a href="https://mistysys.com">Website</a> ·
  <a href="https://mistysys.com/docs">Docs</a> ·
  <a href="https://discord.gg/B5WgSw6uX">Discord</a> ·
  <a href="https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22">Good first issues</a>
</p>

**Tools that people and agents use together.**

Misty is an open-source, multiplayer workspace for desktop and mobile. You and your agents use the same browser, documents, tasks and calendar. In a Space, you share chat, tasks and live documents with your teammates and their agents. AI becomes something you work with, instead of a chatbot you copy answers from.

## Why we're building it

Most AI lives in a chat box, away from the work. People carry the context in and carry the answers back out, and everyone on a team does it alone.

We want agents to work where people already work:

- **The same tools.** A tool in Misty should be good for a person to use by hand and give an agent a proper way to use it too.
- **Multiplayer from the start.** People bring their own agents into a shared Space, and everyone can edit the same live document.
- **You stay in control.** Only you can approve, stop or steer your agents. Bots draft replies, and nothing is posted until you approve it.
- **Yours to run and change.** Agents run on computers you choose, with your own sign-ins. Misty is open source, and you can host the server yourself.

## What it looks like

Your group talks through a trip, an event or a launch in a Space. Your agent turns the conversation into a plan, and you both edit it. It looks up options, puts the costs in a sheet and drafts an update for the group. You change what you don't like, then approve the message.

## What's inside

- **Spaces.** Channels, DMs, calls and shared work for people and their agents.
- **Library.** Pages, docs, sheets, slides and whiteboards, edited live with teammates and agents.
- **Tasks and calendar in one place.** Plan work together, hand a task to your agent, and give it time in your private calendar beside your Bots' work.
- **Build.** Run Claude Code, Codex, Grok, Antigravity or Gemini CLI side by side, on this computer, a paired one or over SSH. Open the files they change, then keep or undo each edit. Agents ask before they look outside their folder.
- **Browser.** Your own tabs, profiles and Chrome extensions beside a chat, next to the pages its agents open. Watch what they do and take over when you want to.
- **Bots.** Agents with a job of their own, one chat that never ends and schedules they keep while you're away. Each lives on the one computer you pick for it.
- **Hub.** Everything you set up for your agents and computers: skills, MCP servers, devices, storage and Git.
- **Mobile.** Follow work, start it and answer approvals from your phone.

## Install

There's no public download yet. Until the first beta is on [Releases](https://github.com/misty-org/misty/releases), build Misty from source with [CONTRIBUTING.md](CONTRIBUTING.md).

## Contributing & Help Wanted

We're actively looking for contributors and design-minded builders, especially **React/TypeScript UI engineers** (`@misty-ui/desktop` + Desktop), **Rust/Tauri systems engineers**, and **product designers**.

1. Browse open [`good first issue`](https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) or [`help wanted`](https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22help+wanted%22) issues.
2. Follow [CONTRIBUTING.md](CONTRIBUTING.md) to get a local build running in ~10 minutes.
3. Say hi in [Discord](https://discord.gg/B5WgSw6uX) if you want help picking a slice or pairing on setup.

## Repositories

- [`misty`](https://github.com/misty-org/misty): The desktop app (Tauri and React) and the phone app (React Native)
- [`misty-ui`](https://github.com/misty-org/misty-ui): Shared React + Tailwind v4 design system (`@misty-ui/desktop`)
- [`misty-server`](https://github.com/misty-org/misty-server): Self-hostable sync, Spaces, and realtime server

Misty is open source under [AGPL-3.0-or-later](LICENSE).

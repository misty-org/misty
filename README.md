<p align="center">
  <img src="desktop/src/shared/assets/branding/misty-icon.png" alt="" width="128" />
</p>

<h1 align="center">misty</h1>

<p align="center">
  <a href="https://mistysys.com">Website</a> ·
  <a href="https://mistysys.com/docs">Docs</a> ·
  <a href="https://discord.gg/B5WgSw6uX">Discord</a> ·
  <a href="https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22">Good first issues</a> ·
  <a href="https://github.com/misty-org/misty/releases">Download</a>
</p>

Misty is an open-source agentic development environment for desktop and mobile. Your agents run on authorized computers using your own engine sign-ins. A [Misty server](https://github.com/misty-org/misty-server) coordinates the team's Spaces. People and their agents can edit the same live document while each person controls their own work.

The [system map](docs/system-map.svg) shows how the parts fit together.

## What's inside

- **Agents on any engine.** Run Claude Code, Codex, Grok, Antigravity or Gemini CLI side by side, inside folders you grant or separate git worktrees, on this computer, a paired one or over SSH. You get approval cards, activity timelines, terminals that keep running, and an embedded browser you can watch or take over.
- **Bots.** Agents with their own computer, private thread, schedules and memory. They can hand work to your other computers.
- **Spaces.** Channels, DMs, calls and live artifacts for people and their agents.
- **Work & Tasks.** Work shows repositories, worktrees, diffs and commits. Tasks holds tasks, pull requests, issues and checks.
- **Library.** Docs, Sheets, Slides, Canvas and Whiteboard, edited live with teammates and agents.
- **Hub.** Skills and MCP servers for your agents.
- **Mobile.** Pair your phone to follow work, start it and answer approvals.

## Install

Download the latest beta build for macOS or Windows from [Releases](https://github.com/misty-org/misty/releases).

## Contributing & Help Wanted

We're actively looking for contributors and design-minded builders, especially **React/TypeScript UI engineers** (`@misty/ui` + Desktop), **Rust/Tauri systems engineers**, and **product designers**.

1. Browse open [`good first issue`](https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) or [`help wanted`](https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22help+wanted%22) issues.
2. Follow [CONTRIBUTING.md](CONTRIBUTING.md) to get a local build running in ~10 minutes.
3. Say hi in [Discord](https://discord.gg/B5WgSw6uX) if you want help picking a slice or pairing on setup.

## Repositories

- [`misty`](https://github.com/misty-org/misty): Desktop and mobile Tauri + React app
- [`misty-ui`](https://github.com/misty-org/misty-ui): Shared React + Tailwind v4 design system (`@misty/ui`)
- [`misty-server`](https://github.com/misty-org/misty-server): Self-hostable sync, Spaces, and realtime server

Misty is open source under [AGPL-3.0-or-later](LICENSE).

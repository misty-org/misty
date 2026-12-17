<p align="center">
  <img src="src/shared/assets/branding/misty-icon.png" alt="" width="128" />
</p>

<h1 align="center">misty</h1>

<p align="center">
  <a href="https://mistysys.com">Website</a> ·
  <a href="https://mistysys.com/docs">Docs</a> ·
  <a href="https://discord.gg/B5WgSw6uX">Discord</a> ·
  <a href="https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22">Good first issues</a> ·
  <a href="https://github.com/misty-org/misty/releases">Download</a>
</p>

Misty is an open-source desktop app (Tauri, Rust, and React) where people and their AI agents work together. Agents run locally on engines you already use (Claude Code, Codex, Grok, or Antigravity) under your own sign-in. Shared Spaces — chat, voice calls, tasks, git diffs, PRs, issues, and live docs — sync through a [Misty server](https://github.com/misty-org/misty-server), hosted or self-hosted. Every agent runs on your computer: Misty holds no model keys and sends no prompts to the server.

## What's inside

- **Agents on any engine.** Run Claude Code, Codex, Grok, or Antigravity side-by-side inside granted folders or isolated git worktrees, with approval cards, activity timelines, and an embedded browser you can watch or take over.
- **Spaces.** Text channels, voice calls, direct messages, and shared agent threads with whoever you invite.
- **Projects.** Tasks alongside native repository Diffs (staging, unstaging, commits, push/pull), Pull Requests, Issues, and Commit history.
- **Library & Rooms.** Collaborative docs, canvases, sheets, slides, and artifacts created with your agents.

## Install

Download the latest beta build for macOS or Windows from [Releases](https://github.com/misty-org/misty/releases).

## Contributing & Help Wanted

We're actively looking for contributors and design-minded builders — especially **React/TypeScript UI engineers** (`@misty/ui` + Desktop), **Rust/Tauri systems engineers**, and **product designers**.

1. Browse open [`good first issue`](https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) or [`help wanted`](https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22help+wanted%22) issues.
2. Follow [CONTRIBUTING.md](CONTRIBUTING.md) to get a local build running in ~10 minutes.
3. Say hi in [Discord](https://discord.gg/B5WgSw6uX) if you want help picking a slice or pairing on setup.

## Repositories

- [`misty`](https://github.com/misty-org/misty) — Desktop & mobile Tauri + React app
- [`misty-ui`](https://github.com/misty-org/misty-ui) — Shared React + Tailwind v4 design system (`@misty/ui`)
- [`misty-server`](https://github.com/misty-org/misty-server) — Self-hostable sync, Spaces, and realtime server

## SDK and MCP

The [SDK](packages/sdk) is a private workspace in this repository. One `npm ci` in the app installs its dependencies. Run `npm run check:sdk` from this directory for the host boundary check, lint, build and tests. The desktop reads TypeScript directly. Node clients and the manifest checker use `npm run build:sdk`.

Misty is open source under [AGPL-3.0-or-later](LICENSE).

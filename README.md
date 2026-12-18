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

Misty is an open-source desktop app (Tauri, Rust, and React) where people and their AI agents work together. Local agents run on your computer on engines you already use (Claude Code, Codex, Grok, or Antigravity) under your own sign-in, with optional SSH remotes or ephemeral cloud VMs. Misty holds no model keys and sends no local prompts to `misty-server`. Shared Spaces for chat, voice and video calls, and live documents sync through a [Misty server](https://github.com/misty-org/misty-server), hosted or self-hosted.

## What's inside

- **Agents on any engine.** Run Claude Code, Codex, Grok, or Antigravity side-by-side inside granted folders or isolated git worktrees (locally, over SSH, or on optional cloud VMs), with approval cards, activity timelines, persistent terminal sessions, and an embedded browser you can watch or take over.
- **Spaces.** Text channels, voice and video calls, direct messages, and shared agent threads with whoever you invite.
- **Work & Tasks.** Local repositories, git worktrees, native diffs (staging, unstaging, commits, push/pull), pull requests, issues, commit history, and tasks.
- **Library & Office.** Collaborative docs, canvases, sheets, slides, and artifacts shared with teammates and agents.
- **Plugins & Mobile.** Declarative and worker plugins, MCP servers, external connectors, and mobile companion pairing.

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

## SDK and MCP

The [SDK](packages/sdk) is a private workspace in this repository. One `npm ci` in the app installs its dependencies. Run `npm run check:sdk` from this directory for the host boundary check, lint, build and tests. The desktop reads TypeScript directly. Node clients and the manifest checker use `npm run build:sdk`.

Misty is open source under [AGPL-3.0-or-later](LICENSE).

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

Misty is an open-source agentic development environment for desktop and mobile. Your agents run on authorized computers using your own engine sign-ins. A [Misty server](https://github.com/misty-org/misty-server) coordinates the team's Spaces. People and their agents can edit the same live document while each person controls their own work.

Read the [architecture decision](docs/architecture.md), [implementation plan](docs/delivery.md) and [migration gates](docs/migration.md) for the target design, including server-backed memory and dedicated Bot computers. The plan distinguishes planned capabilities from current behavior.

## What's inside

- **Agents on any engine.** Run Claude Code, Codex, Grok, or Antigravity side-by-side inside granted folders or isolated git worktrees (locally, over SSH, or on optional cloud VMs), with approval cards, activity timelines, persistent terminal sessions, and an embedded browser you can watch or take over.
- **Spaces.** Channels, calls, private conversations and live artifacts for people and their agents.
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

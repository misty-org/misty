# Contributing to Misty

Thanks for helping build Misty. This guide covers local setup, project layout, UI and ACL rules, and PR verification.
Coding agents read [AGENTS.md](AGENTS.md), which also has the product rules.

## Picking something to work on

- Start with [`good first issue`](https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) or [`help wanted`](https://github.com/misty-org/misty/issues?q=is%3Aissue+is%3Aopen+label%3A%22help+wanted%22) issues.
- Drop a quick comment on an issue before starting so nobody duplicates work, or hop into [Discord](https://discord.gg/B5WgSw6uX) to ask questions.

## Repository layout

| Path | What lives there |
| --- | --- |
| `desktop/src/` | React + TypeScript frontend organized by feature under `desktop/src/features/`. Shared UI primitives live in [`misty-ui`](https://github.com/misty-org/misty-ui) (`@misty/ui`). |
| `packages/runtime/` | The private `@misty/runtime` package: live rooms, and the tools agents call in a Space. A root install links it. |
| `packages/work/` | The private `@misty/work` package: how agent turns, steps, plans and Bot runs are read. The desktop and phone apps share it, so it uses nothing only one of them has. |
| `packages/{docs,sheets,slides,canvas}/` | Native Rust/WASM office document engines. See [packages/README.md](packages/README.md). |
| `packages/browser-harness/` | A typed client for Chromium's debugging protocol. Agents don't use it yet. |
| `desktop/src-tauri/` | Tauri 3 app, native commands, permissions (`desktop/src-tauri/permissions/`), and the agents host (`crates/misty-agents`). See its [README](desktop/src-tauri/README.md). |
| `mobile/` | The phone app, in React Native with Expo. It has its own lockfile; see its [README](mobile/README.md). |
| `harness/` | The page runtime agents use in the Chromium browser, and its tests. |
| `tasks/` | Dev runner (`npm run tauri`) and Node tests for injected browser scripts. |
| `.githooks/` | Public-history audit script (`check_public_history.py`). |
| `docs/` | The system map, the [design system](docs/design/DESIGN.md) with the generated UI rules (`npm run design:rules`), the [security architecture](docs/security.md) and the [terminal API](docs/terminal-api.md). |
| `packaging/` | Installers for Homebrew, Scoop, npm, Linux and WSL. |

## Prerequisites

- **Git** and **GitHub CLI (`gh`)** (used by issues and pull requests in Tasks; run `gh auth login` once).
- **Node.js 24.12+** and **npm 11+**.
- **Rust via `rustup`:** `rust-toolchain.toml` pins the expected toolchain (currently `1.96.0`; Tauri 3 needs `1.95+`).
- **Zig 0.16:** builds the terminal engine from Ghostty's source, which the first build fetches from GitHub. On a Mac, `brew install zig@0.16`.
- **Platform build tools:** Xcode Command Line Tools on macOS, or Visual Studio Build Tools (C++ workload) on Windows.
- **macOS signing (optional for local dev):** An Apple Development signing certificate in Xcode keeps Keychain grants alive across rebuilds. Set `MISTY_DEV_SIGNING_IDENTITY` if you have multiple identities.

## Get started

```sh
git clone https://github.com/misty-org/misty-ui.git
git clone https://github.com/misty-org/misty.git
(cd misty-ui && npm ci)
cd misty
npm ci
npm run tauri dev
```

This starts Vite and the Tauri app together and automatically rebuilds Rust when native files change.

- **Connecting a server:** Set `MISTY_PUBLIC_API_URL` in your shell or pick a server in the app. To run your own server locally, see [misty-server](https://github.com/misty-org/misty-server).
- **Developing with local `@misty/ui`:** Clone [`misty-ui`](https://github.com/misty-org/misty-ui) alongside `misty` (`../misty-ui`). When changing `@misty/ui` exports or JSDoc, run `npm run catalog && npm run typecheck && npm test` inside `misty-ui`.

## Adding a new Tauri command (important)

Misty enforces strict Tauri 3 command ACLs. Whenever you add a `#[tauri::command]`:

1. Register it in `desktop/src-tauri/src/app/handlers/more_commands.rs`.
2. Add its snake_case name to `desktop/src-tauri/permissions/app_commands.in`.
3. Add `"allow-<kebab-case-name>"` to the matching set in `desktop/src-tauri/permissions/actions/actions.toml`.
4. Verify with `cargo test --manifest-path desktop/src-tauri/Cargo.toml --lib app_command_policy`.

Commands missing from the ACL files will compile but be rejected at runtime.

## UI rules

Everything visible in `misty` is built from `@misty/ui`:

- Update or extend `@misty/ui` first instead of styling raw HTML controls or picking one-off colors inside `misty`.
- Use standard `md` (`h-8`, 32px) buttons; avoid `size="sm"` buttons in toolbars, settings rows, and dialogs.
- No keyboard shortcut hints (`<Kbd>`) inside popups or dialogs.
- Use semantic tokens (`text-tone-green`, `text-tone-violet`, `text-tone-red`, `text-tone-amber`, `text-tone-blue`, `Badge tone/color`) instead of raw Tailwind palette colors or hardcoded hex strings.
- Sentence case for labels, buttons, and headings; fade overflowing labels with `OverflowFadeText` instead of CSS ellipsis.
- Always confirm destructive actions (`useConfirmDelete` / `ConfirmDeleteDialog`).
- Surface real Tauri rejection strings in errors (Tauri rejects with strings, not always `Error` instances).

## Verification before opening a PR

```sh
# Frontend format, lint, typecheck & tests
npm run check:format
npm run lint
npm run typecheck
npm run typecheck:runtime
npm test

# Rust compilation & ACL policy test
cargo test --manifest-path desktop/src-tauri/Cargo.toml --lib app_command_policy
```

Keep files focused (~300 lines where practical), extend existing components rather than creating parallel ones, and leave no dead code behind.

## Commits

- Use **Conventional Commits** (`feat(projects): ...`, `fix(ui): ...`, `docs(contributing): ...`).
- Keep commits small and focused.
- Never edit an already-run database migration; add a new migration instead.

## License & Security

- Misty is licensed under [GNU AGPL-3.0-or-later](LICENSE) with the attribution term in [NOTICE](NOTICE). By opening a PR you agree your contribution is licensed under the same terms.
- Report security issues privately; see [SECURITY.md](SECURITY.md).

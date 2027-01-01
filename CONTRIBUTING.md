> **READ ONLY — do not edit unless explicitly asked.**

# Contributing to Misty

Setup, repo layout, checks, and PR rules. For product rules and agent guidance, see [AGENTS.md](AGENTS.md).

## Layout

| Path | Purpose |
| --- | --- |
| `desktop/src/` | React + TypeScript frontend (`features/`). Shared UI lives in `../misty-ui` (`@misty-ui/desktop`). |
| `desktop/src-tauri/` | Tauri 3 app, ACLs (`permissions/`), and `crates/misty-agents`. See [README](desktop/src-tauri/README.md). |
| `packages/runtime/agent/` | `@misty/runtime`: live rooms and Space agent tools. |
| `packages/work/` | `@misty/work`: shared agent turns, steps, plans, and Bot runs (`desktop/` + `mobile/`). |
| `packages/{docs,sheets,slides,canvas}/` | Rust/WASM office engines. See [packages/README.md](packages/README.md). |
| `packages/runtime/browser-harness/` | Typed CDP client (unused by agents yet). |
| `mobile/` | React Native (Expo) phone app with its own lockfile. See [README](mobile/README.md). |
| `harness/` | Chromium page runtime for agents. |
| `scripts/` | Dev runner (`npm run tauri`) and Node script tests. |
| `pkg/` | Homebrew, Scoop, npm, Linux, and WSL installers. |

## Prerequisites & start

- Node.js 24.12+, npm 11+, Git, `gh` CLI
- Rust via `rustup` (pinned in `rust-toolchain.toml`, Tauri 3 needs 1.95+)
- Zig 0.16 (`brew install zig@0.16` on macOS) for Ghostty's terminal engine
- Xcode CLT (macOS) or VS Build Tools C++ (Windows)

```sh
git clone https://github.com/misty-org/misty-ui.git
git clone https://github.com/misty-org/misty.git
(cd misty-ui && npm ci)
cd misty && npm ci && npm run tauri dev
```

Set `MISTY_PUBLIC_API_URL` or pick a server in the app (`misty-server`). When editing `../misty-ui`, run `npm run catalog && npm run typecheck && npm test` there.

## Adding a Tauri command

Every `#[tauri::command]` must be added in 3 places or it will fail at runtime:

1. Register in `desktop/src-tauri/src/app/handlers/more_commands.rs`
2. Add snake_case name to `desktop/src-tauri/permissions/app_commands.in`
3. Add `"allow-<kebab-case-name>"` to `desktop/src-tauri/permissions/actions/actions.toml`

Verify with `cargo test --manifest-path desktop/src-tauri/Cargo.toml --lib app_command_policy`.

## Checks before a PR

```sh
npm run check:format
npm run lint
npm run typecheck
npm run typecheck:runtime
npm test
cargo test --manifest-path desktop/src-tauri/Cargo.toml --lib app_command_policy
```

## Commits & license

- Use Conventional Commits (`feat:`, `fix:`, `docs:`). Keep commits small and focused.
- Never edit an already-run database migration; add a new one.
- Licensed under [AGPL-3.0-or-later](LICENSE) with attribution in [NOTICE](NOTICE). Report security issues privately per [SECURITY.md](SECURITY.md).

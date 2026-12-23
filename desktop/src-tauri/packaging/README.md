# Building and checking `misty-agents`

`misty-agents` is the program that runs agents and terminals. It ships inside the desktop app. Run every command from the app root.

## Check the sources

- `node tasks/worker_sources.ts` checks a fresh archive of HEAD. Give a commit or tag to check that instead.
- `node tasks/worker_sources.ts --worktree` checks the files on disk, untracked ones included. A pass here does not prove that a commit holds the changes.
- `node tasks/worker_sources.ts HEAD --inventory` compares the archive with the files on disk, and fails if they differ. Run it before cutting a release.
- `node --test tasks/worker_sources.test.ts tasks/worker_bundle.test.ts tasks/agents_program.test.ts tasks/windows_workers.test.ts` tests the build tasks.

These only read. They do not build, sign or run anything.

## Build the desktop app

Use `npm run tauri -- build`. It builds `misty-agents` first and records its digest. Tauri checks that digest just before making the bundle, and stops if the file changed or is empty. `npm run tauri -- bundle` builds `misty-agents` itself first.

## Build only `misty-agents`

The output folder must not exist yet, but its parent must.

```sh
node tasks/worker_sources.ts HEAD --export ../misty-workers
cd ../misty-workers
node tasks/agents_program.ts dev --offline
```

- You need the toolchain in `rust-toolchain.toml`, Zig 0.16 and the target's SDK. npm is not needed.
- `--offline` works only when Cargo's packages are already downloaded. The first build also fetches Ghostty's source from GitHub.
- Use `build` for an optimized build. Add `--target TRIPLE` for another CPU, or `--target universal-apple-darwin` for both kinds of Mac.
- The copy for Tauri goes to `desktop/src-tauri/target/workers`.

For Windows, see the [Windows guide](windows/README.md).

## Linux

Linux bundles are experimental. The build runs for GNU targets, but the desktop host and the document worker do not start on Linux yet, and there is no sandbox for shells there.

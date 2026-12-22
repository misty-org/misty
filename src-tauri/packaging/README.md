# Desktop worker delivery

From the app root, run `node tasks/worker_sources.ts` to inspect the worker files in a fresh archive of HEAD. Supply a commit or tag as the first argument to inspect a release candidate. Use `node tasks/worker_sources.ts --worktree` to check the current source files, including nonignored untracked work. A passing worktree check alone cannot establish that a release contains the changes.

Each check uses a temporary directory and read-only Git commands. It verifies both Cargo binary targets with offline metadata, compares the pinned terminal dependency revisions, checks Rust module paths and embedded resources, validates ConPTY notice digests and verifies both Tauri sidecar entries. It reports a digest of the selected worker sources. It does not build, sign or run the workers.

Run `node --test tasks/worker_sources.test.ts tasks/worker_bundle.test.ts tasks/agents_program.test.ts tasks/windows_workers.test.ts` for the source, staging and pre-bundle fixtures. See the [Windows worker guide](windows/README.md) for the Microsoft SDK and optional ConPTY package.

## Desktop release preflight

Run `node tasks/worker_sources.ts HEAD --inventory` in the full Misty checkout before cutting a release. Replace `HEAD` with a candidate commit or tag as needed. It compares the actual Git archive to the local export, lists missing, changed and extra paths, and exits unsuccessfully on differences or failed validation. The separate ignored list is informational and excludes build output. The check includes the embedded font paths from the four local document crates and their package notices. The desktop compiles those dependencies even though the two worker binaries alone do not.

For a desktop build, use the project launcher with `npm run tauri -- build`. During the build the launcher records a one-use digest of the target, optimization profile and both worker files. Tauri checks the pair again immediately before creating the bundle. A changed file, dangling symlink or zero-byte placeholder stops packaging. With a separate `npm run tauri -- bundle` invocation, the hook builds the two locked workers for the requested target and profile first. The hook does not run desktop workers for phone targets. Building a bundle requires the full desktop checkout, dependencies, toolchain and release configuration.

## Standalone worker builds

Use a new destination with an existing parent. From the Misty checkout, export a commit for release checks or substitute `--worktree` for `HEAD` to include local, untracked changes.

```sh
node tasks/worker_sources.ts HEAD --export ../misty-workers
cd ../misty-workers
node tasks/agents_program.ts dev --offline
```

The export includes both Cargo lockfiles, local dependencies, the build tasks, the host restart and paired tests, LICENSE and NOTICE. The report includes a content digest of every exported file ordered by relative path. The exporter refuses an existing destination. The digest identifies the source inputs and does not certify the resulting executables.

Use Node with native TypeScript support, the Rust toolchain in `rust-toolchain.toml`, Zig 0.16 and the target SDK. With `--offline`, the Cargo registry, Git dependencies and matching Rust target must already be cached. No npm install, Tauri frontend, app launch, signing or desktop installer is involved. Use `build` for optimized workers or `dev` for debug workers. Add `--target TRIPLE` for the corresponding CPU or `--target universal-apple-darwin` for both Mac slices.

The task stages the target-suffixed binary under `src-tauri/target/workers` for Tauri and keeps the plain executable under `src-tauri/target/[TRIPLE/]debug` or `release`.

## Linux packaging fixtures

The worker task understands x86_64 and aarch64 Linux GNU and MUSL targets. It checks executable permissions, ELF class and byte order, architecture, image type and entry point before replacing the staged worker. Desktop bundles inherit the `externalBin` entry from the common Tauri configuration.

Linux packaging is experimental and requires explicit bundle selection. The desktop host launcher and the confined document worker currently decline Linux startup. The macOS and Windows shell sandboxes have no Linux equivalent in this checkout. A successful staging check alone does not indicate a usable Linux desktop.

# Building and checking `misty-agents`

`misty-agents` is the program that runs agents and terminals. It ships inside the desktop app. Run every command from the app root.

## Check the sources

- `node scripts/worker_sources.ts` checks a fresh archive of HEAD. Give a commit or tag to check that instead.
- `node scripts/worker_sources.ts --worktree` checks the files on disk, untracked ones included. A pass here does not prove that a commit holds the changes.
- `node scripts/worker_sources.ts HEAD --inventory` compares the archive with the files on disk, and fails if they differ. Run it before cutting a release.
- `node --test scripts/worker_sources.test.ts scripts/worker_bundle.test.ts scripts/agents_program.test.ts scripts/windows_workers.test.ts` tests the build tasks.

These only read. They do not build, sign or run anything.

## Build the desktop app

Use `npm run tauri -- build`. It builds `misty-agents` first and records its digest. Tauri checks that digest just before making the bundle, and stops if the file changed or is empty. `npm run tauri -- bundle` builds `misty-agents` itself first.

## Build only `misty-agents`

The output folder must not exist yet, but its parent must.

```sh
node scripts/worker_sources.ts HEAD --export ../misty-workers
cd ../misty-workers
node scripts/agents_program.ts dev --offline
```

- You need the toolchain in `rust-toolchain.toml`, Zig 0.16 and the target's SDK. npm is not needed.
- `--offline` works only when Cargo's packages are already downloaded. The first build also fetches Ghostty's source from GitHub.
- Use `build` for an optimized build. Add `--target TRIPLE` for another CPU, or `--target universal-apple-darwin` for both kinds of Mac.
- The copy for Tauri goes to `desktop/src-tauri/target/workers`.

For Windows, see the [Windows guide](windows/README.md).

## Linux

Linux bundles are experimental. The document worker gives up files, the network and starting programs through seccomp, and refuses to run where the kernel has none. Commands Misty runs for agents are held by Landlock and seccomp, and are refused where the kernel has no Landlock (before Linux 5.13).

Release builds keep the key to Misty's secrets in a file only its owner can open. A program that runs as the same person, agents included, can read it.

### The program for SSH servers

The desktop app can set up `misty-agents` on a Linux server over the person's own SSH. It needs Docker to build:

```sh
bash scripts/linux_agents.sh program
```

A development build of the app takes the file from `desktop/src-tauri/target/linux-agents`. For a release:

1. Run `bash scripts/linux_agents.sh program --release x86_64`, and the same with `aarch64`.
2. Build the desktop app after that, on the same checkout. It keeps both checksums, and warns when one is missing.
3. Add both `misty-agents-linux-*` files to the GitHub release named `v` and the app's version.

The app downloads the file for the server's CPU from that release and refuses one with another checksum. A copy of the app built without them says so instead of installing.

## Add a computer without the desktop app

Run these on that computer, in its own terminal. They refuse to run from an agent or inside Misty.

```sh
misty-agents host sign-in --server https://misty.example
misty-agents host folder allow ~/projects/site
misty-agents host remote-control on
misty-agents host start
```

- `sign-in` shows a code. Approve it in Misty on a device you already use. Control from your other devices stays off until you turn it on here.
- `host start` is for Linux with systemd. It also starts Misty whenever you sign in to that computer. To keep it running while you are signed out there, run `loginctl enable-linger`. `host stop` ends it.
- Elsewhere, or in a container, use `host run`. It runs until you press Control-C.
- `host status` shows the account, the connection and the allowed folders. `host folder remove` takes a folder back.
- `host sign-out` ends the sign-in here and on the server. Use it before signing in to another account.
- Without a terminal, add `--without-terminal`.

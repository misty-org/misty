# The misty command

One `misty` command for people and agents.

- **Work on Misty:** set up a computer, run the local server, run the checks, and build and publish releases. It finds
  misty-server, misty-cloud, misty-website and misty-ui beside this repository when it runs.
- **Use Misty:** in a chat, an agent can also open pages, work on tasks and do everything else Misty has tools for. Those
  commands are part of the app (`../misty-agents/src/host/command`), so they work on computers
  without this package too. Run `misty help` in a chat to see them.

## Install

```sh
cargo install --git https://github.com/misty-org/misty misty-cli --locked
```

The crate is `misty-cli` and the command is `misty`. To install the copy you are working on, and the git hooks with it,
run this in the repository:

```sh
cargo install --path desktop/src-tauri/crates/misty-cli --locked
misty hook install
```

Run `misty` with no command and it asks what you want to do, one step at a time. You don't need it to work on the app:
`npm run tauri dev` is enough.

`misty <name>` also runs a program called `misty-<name>` when one is installed. Such a program can build on the
`extension` module of this crate.

[`docs/commands.md`](docs/commands.md) lists every command, where settings live and how to release.

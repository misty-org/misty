# The misty command

One `misty`, for you and for every agent. All of it is in this crate.

- **Use Misty:** in a chat, an agent opens pages, works on tasks and does everything else Misty has tools for. This crate
  passes on what was typed, and the Misty that runs the chat carries it out under the agent's permits
  (`../misty-agents/src/host/command`). In your own terminal most of it works too, as you: `misty tasks --team Web`.
- **Your chats and this computer:** `misty start`, `list`, `resume`, `follow`, `misty host` and so on, from your terminal.
- **Work on Misty:** `misty dev` sets up a computer, runs the local server, runs the checks, and builds and publishes
  releases. It finds misty-server, misty-cloud, misty-website and misty-ui beside this repository when it runs.

`misty help` lists what works where you type it, and `misty commands <words>` finds a command.

## Install

The app carries the command: its own program, misty-agents, becomes `misty` when it is started by that name. Turn on
**Misty command** in the app to have it in your terminal.

To complete commands with Tab, give your shell what `misty completion zsh`, `bash` or `fish` prints.

To work on Misty without the app, install it from this crate. It is the same command:

```sh
cargo install --git https://github.com/misty-org/misty misty-cli --locked
```

To install the copy you are working on, and the git hooks with it, run this in the repository:

```sh
cargo install --path desktop/src-tauri/crates/misty-cli --locked
misty dev hook install
```

Run `misty dev` with nothing after it and it asks what you want to do, one step at a time. You don't need it to work on
the app: `npm run tauri dev` is enough.

`misty dev <name>` also runs a program called `misty-<name>` when one is installed, and `misty cloud` runs misty-cloud's.
Such a program can build on the `extension` module of this crate.

[`docs/commands.md`](docs/commands.md) lists every command, where settings live and how to release.

# Misty Terminal

The desktop bundles this private Cargo workspace as `misty-tui`. It contains the TUI client, layout, render loop, CLI, server, manifests and integrations from [Herdr 0.9.5](https://github.com/herdrdev/herdr/tree/fc0f99a5c54e40e60270c4f91c20ebaef03bb924), licensed under [Apache 2.0](LICENSE). The [agents host](../../src-tauri/crates/host/HERDR.md) separately reuses Herdr modules and supplies the desktop's scoped PTY. Both use the same pinned Ghostty and portable-pty sources. The two protocols have distinct owners.

## Desktop behavior

- A person starts a session in Terminal or the Workbench. The desktop checks its profile, Space, window and account, then opens a private working directory or an explicitly linked folder. Opening an existing session attaches to the live PTY. Changing mode leaves its processes running.
- The desktop host chooses the executable and isolates its socket, configuration and session. The renderer never supplies the executable. Private TUI sessions stay out of general shell inventories.
- The desktop's v2 handshake negotiates TUI support per connection. When an older host is still running, Shells can open a linked folder. New Herdr and private shell launches need a compatible host. A renderer reload remembers the selected client and detach state for that window, then checks the native inventory before reattaching.
- The TUI owns its panes, prefix, search, copy mode, resize, session persistence and redraws. The desktop continues to offer the original Shells and T3 workflows. No hosted agent runner is involved.
- Misty-managed panes share a single divider, including nested splits. To keep separate frames, set `pane_gaps = true` under `[ui]` in the private configuration. Standalone Herdr keeps its own default.
- The default palettes in `src/app/misty_palette.rs` come from Misty UI. Run `node tasks/terminal_theme.ts` in the app checkout when its colors change. Preserve named theme overrides.
- New managed sessions start with keyboard focus in a pane. Use **Ctrl+B** followed by **?** for the default shortcuts. Set `onboarding = true` in the private config to open the original Herdr welcome and integration settings at the next launch.

### Local sessions and paired computers

On this computer, **Start Herdr** and **New terminal** use an app-managed directory for the current account, profile and Space. The host creates the directory under `.misty/terminal-scratch` and rejects links. This creates no project or agent file grant. **Open folder** retains the native project picker. On macOS the scratch process uses a separate Seatbelt profile, a private home and a private temporary directory. On Windows the user-launched PTY uses the operating system account's permissions. A private working directory alone provides no OS-level confinement. The desktop host launcher currently supports macOS and Windows.

The **Herdr sessions** menu opens a new shell in the same project or private folder. **Terminal actions** in Shells opens the matching Herdr client, reusing one if it is running. Both actions keep the original process alive. **Reconnect** still works after switching views in the same window. The renderer keeps closed clients' folder names in memory only. Misty checks the folder again on launch. After reloading the window, choose the approved project again if the client was closed. Herdr restores the saved layout and pane history when available.

Choose **Herdr sessions** → **Rename Herdr session** to label the current local client. Clearing the field restores the folder label. The label follows the live client through detach and reattach. Closing the client clears the label. Herdr's own workspace, tab and pane names persist in its saved layout. To rename them, press **Ctrl+B**, then **Shift+W**, **Shift+T** or **Shift+P** respectively.

Workbench’s floating terminal and full Terminal share the selected local client for the same account, profile, window and Space. On first use, Workbench defaults to **Shells** and Terminal defaults to **Herdr**. Use the floating title switcher to choose either client. **Open in Terminal mode** keeps the Herdr session or focused shell split, including a deliberate detach. Returning directly to Workbench reopens an expanded panel unless you detached the client or another split still displays it. From a local session, choose **Continue in Workbench** or press **⌘⌥A** on macOS. Shells remembers your Terminal or Chat choice while the pane is live. A saved transcript requires fresh native verification on each attachment. Selecting another Space never moves the process there. Paired computer controls stay in full Terminal.

In **Shells**, use **Terminal actions** → **Switch terminal** or press **Ctrl+B**, then **W** or **G** to search this workspace’s local tabs and panes by name, folder, agent or status. Press **Ctrl+B**, then **?** for the shortcut list. Inside **Herdr**, these keys use the TUI's own navigator and help.

On macOS, Command-click or Option-click a web address to open it in your browser. For an OSC 8 link with a display label, Misty shows the actual HTTP or HTTPS destination for confirmation. Herdr retains its own Control-click behavior. Misty does not search the local file system for paths printed inside Herdr or a paired session.

When a local shell in **Shells** exits, its last output stays selectable in the attached view. Returning to a closed shell from another view offers **Close pane**. Opening a new shell takes a separate action. On each attachment, Shells and Herdr request fresh output from the host after it checks ownership. A private shell does not search linked folders for files or saved agent conversations. The original T3 terminal keeps its existing replay and relaunch behavior.

**Choose computer** is available in a signed-in Personal workspace. The other computer must be online, belong to the same account, support the scoped terminal protocol and have remote control enabled. A different device also requires two-factor authentication. Only active personal agent project roots are offered. The user chooses **New shell** or, if the computer advertises its bundled client, **Start Herdr** for a specific project. The CLI runs on that computer. Misty's existing device relay transports signed requests and terminal output. A failed connection never redirects input to a local shell.

**Detach** leaves the client on the paired computer. **Reconnect** reuses its live ID and requires the initiating device and proof key, the same account and the project still active. Each paired Herdr server belongs to one account, trusted device key and approved project. Closing a client leaves Herdr in charge of its panes. A disconnected client never replays pending keystrokes. Paired sessions cannot take over an existing desktop-only TUI, scratch directory, Space session or arbitrary SSH machine. Pairing does not install software or forward credentials. The standalone Herdr machine catalog uses a different protocol.

Paired Herdr selections use OSC 52. Local Herdr uses the same fallback if native copy fails. Choose **Copy** on the viewing computer to accept up to 64 KiB of UTF-8 text. Requests to read the clipboard, invalid data and detached selections are ignored. The paired client disables its native text and image clipboard shortcuts on the host. Local Herdr keeps its platform shortcuts.

### Session commands and plugins

From a running Herdr pane, use the bundled executable in `HERDR_BIN_PATH`. These examples use a POSIX shell.

Completion scripts target `misty-tui` in Bash, Zsh, Fish, Elvish and PowerShell. An explicit `herdr` executable alias keeps that command name. The wire protocol, JSON API schema and version string stay compatible with the pinned Herdr version.

```sh
"$HERDR_BIN_PATH" status server --json
"$HERDR_BIN_PATH" session list --json
"$HERDR_BIN_PATH" pane list
"$HERDR_BIN_PATH" plugin list --json
"$HERDR_BIN_PATH" integration status
"$HERDR_BIN_PATH" server reload-config
```

The host provides the config file in `HERDR_CONFIG_PATH`. Herdr plugin settings, state and logs are scoped to this desktop session. The plugin catalog inside this TUI uses Herdr's own format. Legacy plugin settings migrate from direct child directories only, skipping links. Use `session list --json` to find the session directory with `herdr-client.log` and `herdr-server.log`. The default log records lifecycle metadata. The managed session name resolves to the host's short socket even in named commands. A live session cannot be deleted.

The native integration settings and CLI can install or remove OpenCode and Kilo hooks on request within the session’s XDG directories. Other CLIs continue to run normally. Misty leaves global agent hooks untouched. Herdr plugins can run local build steps and commands, so review their source before installing.

## Differences to retain when refreshing upstream

- The package, lockfile and binary name are local. Cargo pins the upstream PTY libraries. The desktop packages both workers through `tasks/agents_program.ts`.
- The app, theme, client settings, onboarding and command entry points use Misty defaults. The platform launcher preserves the host sandbox on macOS. Sound uses Misty's Warm Keys cues.
- Misty ships the detection manifests and updates the binary. The bundled build declines remote installation, binary self-updates and changes to global agent hooks. Keep scoped integration configuration local to the session. Upstream help, schema and test fixtures also describe features of standalone Herdr.
- For an update, compare the upstream revision to the matching paths under `src/`, keep the locally marked adaptations and regenerated palette, review the license and dependencies, and rerun the integration tests. Retain the upstream `CHANGELOG.md` in this package for the release notes fixture. It describes standalone Herdr releases.

## Verification

From the app checkout, build with Zig 0.16 and the Rust toolchain used by the desktop host. The first build can require network access for pinned dependencies.

```sh
node --test tasks/agents_program.test.ts tasks/terminal_theme.test.ts tasks/run_windows_desktop.test.ts
node --input-type=module -e 'import { checkWorkerSources } from "./tasks/worker_sources.ts"; console.log(checkWorkerSources(process.cwd()))'
npm test -- FloatingTerminalHandoff LocalTerminalLinks.test TerminalView.test
cargo test --locked --manifest-path packages/terminal-tui/Cargo.toml --test desktop --test managed_integrations --test managed_plugins --test broken_pipe --test command_contract
node --input-type=module -e 'import { buildAgentsProgram } from "./tasks/agents_program.ts"; buildAgentsProgram(["dev"])'
```

The Unix desktop tests run the real binary with disposable homes and private sockets. They verify nested keyboard splits, shared dividers, selection, renaming, focus, reconnect and cold restoration. The macOS copy test uses an isolated failing copy provider and checks the OSC 52 payload without touching the system pasteboard.

On macOS the build checks both worker executables for nonempty files and the requested CPU architectures before publishing either to `src-tauri/target/workers`. Staging workers leaves running app processes and terminal sessions untouched.

The managed plugin test exercises install, build, update and uninstall against a temporary Git repository with file transport only. It also verifies another private session cannot see the plugin. The integration tests exercise opt-in hooks using disposable config directories.

For the host boundary checks, run these commands on a PTY-capable Unix development machine. Each explicit test uses its own temporary home. The first checks fresh scratch and project launches, SGR mouse focus, keyboard input, live label replay, client replacement, live palette changes, CLI access from a pane and two-pane restoration after stopping the private server. It links, enables and invokes a local plugin, verifies its log, disables it and checks that setting after restoring the server. On macOS it also probes a neighboring test directory to confirm scratch access is denied.

The second uses two test signing keys, an in-memory host transport, a real shell and the bundled Herdr client. It checks the optional welcome screen, settings, a full-screen reconnect, a second device being refused and deactivation of the project stopping further output. This test does not contact physical devices or exercise the network relay.

The scratch handoff test opens two ordinary PTYs in separate test Spaces. It checks the private working, home and temporary directories, rejects extra file grants, and verifies that a replacement viewer reconnects to the same shell process. On macOS it also checks that one Space cannot read or write a file in the other Space’s scratch directory.

```sh
cargo build --locked --manifest-path packages/terminal-tui/Cargo.toml --bin misty-tui
cargo test --locked --manifest-path src-tauri/Cargo.toml -p host --lib -- --ignored --exact terminals::tui::bundled_tui_opens_in_an_isolated_host_pty remote_control::tests::paired_shell_signs_and_reconnects_in_an_isolated_host terminals::tui::scratch_shells_keep_their_space_across_a_viewer_handoff
```

The Windows dev runner places its temporary desktop executable beside both sidecars. A Windows protocol cross-check covers the login host’s versioned staging, including absent and placeholder clients. The full Windows PTY and Ghostty build still needs the Microsoft CRT and Windows SDK plus a Windows runtime test. The Linux desktop worker sandbox and host launcher have no supported implementation in this checkout.

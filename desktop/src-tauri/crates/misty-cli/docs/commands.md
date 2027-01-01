# misty commands

Everything the `misty` command does, with its settings and how to release.

## Running it

- Run it in place with `cargo run --`.
- `--workspace <folder>` or `MISTY_ROOT` points it at another folder of checkouts.
- Run `misty dev hook install` again after moving the binary, since the hooks call it by path.

## Using Misty

Everything Misty can do is `misty <part> <command>`, such as `misty teams task-create "Fix the login" --team Web`. An
agent types it in its chat. You can type it in a terminal of your own while Misty is open and you are signed in.

| Command | What it does |
| --- | --- |
| `misty help`, `misty help <part>`, `misty <part> --help` | Says what there is, and what a command takes. `misty help --all` lists every command with what it does. |
| `misty commands <words>` | Finds the commands these words are about. |
| `misty mcp list\|tools\|call\|resources\|read` | Uses the MCP servers set up on this computer: the ones added in Misty, and the ones Claude Code, Codex, Grok and Antigravity have for all their work. A server from a folder's own files isn't among them. |
| `misty mcp add <name> --argv '["npx","…"]' [--secret-names API_KEY]`, `misty mcp add <name> --url https://… [--secret-names Authorization]` | Sets one up in Misty. The owner always sees the command or address first. Keys are only named here: the owner enters them in Misty. |
| `misty mcp set-enabled <name> true\|false`, `misty mcp remove <name>` | Changes one that was set up in Misty. |
| `misty cache list`, `misty cache clear [--query <words>]` | Shows or forgets the lists Misty keeps in memory for a few minutes: an MCP server's tools, and your Spaces, teams, channels, members and projects. |
| `misty batch < steps.txt` | Runs one command from each line, and stops at the first that fails. |
| `misty completion zsh\|bash\|fish` | Prints what your shell needs to complete commands. |

Every one of these commands also takes:

| Flag | What it does |
| --- | --- |
| `--json` | Prints one line: `{"ok":true,"result":…}`, or `{"ok":false,"error":{"code":…,"message":…}}`. The code is `failed`, `usage`, `waiting`, `refused`, `confirm`, `unavailable` or `unknown`, which means nobody can say whether it was done. |
| `--dry-run` | Says what it would do, which right it needs, and whether that is allowed, asks the person or is refused. Nothing is done. |
| `--fresh` | Doesn't use what Misty kept. |
| `--args '{…}'` | Gives fields as JSON. |

| Ends with | When |
| --- | --- |
| 0 | It is done. |
| 1 | It failed, or Misty didn't answer. |
| 2 | It was typed wrong. |
| 3 | It waits for the person. In a chat, `misty wait` goes on waiting. |
| 4 | It was refused, or you didn't say yes. |

### In your own terminal

What you type there is done as you, with your own sign-in, and is written down as started from the terminal. What can't be
undone asks you first, and only a yes typed there counts. What works on a chat's folder, its pages or its agents, files,
and terminals aren't available there, and neither is sending or saving a file through the server.

Misty only takes such a command when the system shows that a person typed it: it was started by a shell, in the window of
a plain terminal program that the system opened, it is in front there, and nothing else is in between. So it doesn't work
in a script, in tmux or screen, over SSH, in an editor's terminal, in one of Misty's own terminals or from an agent, and
not yet on Windows. When more than one account runs on this computer, put `--account <name>` first.

## Commands for this computer and for Misty's code

| Command | What it does |
| --- | --- |
| `misty dev setup [all\|server\|desktop\|cloudflare]` | Prepares this computer: misty's npm packages, the server's development keys and settings, the Cloudflare tunnel, DNS and development bucket. `setup server` writes what is missing: Misty's own policy into misty.conf `[server]` (asking on a terminal for the owner's email, which you may leave blank) and the development defaults into the provider files (the database's names and port in `database.env`, the call ports in `livekit.env`), moves what it finds in older `.env` files, and makes the development keys, the database's passwords among them. `setup desktop` installs misty's npm packages. `setup cloudflare --hostname <api hostname> --apply` finds the zone and account from the token, makes the tunnel, its DNS, a bucket with a key that reaches only it, and writes `R2_ENDPOINT` and `R2_BUCKET` into `cloudflare.env` and `MISTY_URL` into `[server]`. |
| `misty dev doctor [all\|server\|desktop\|cloudflare\|release]` | Checks tools, settings and service health, naming each missing or misplaced setting and where it goes: a provider's values belong in that provider's `.env` file, Misty's own policy in misty.conf. `desktop` checks the desktop toolchain and reports settings left over in `.env/client`. `--fix` makes missing files, keys and values without changing any that are set. It notes when the development database still has the old password `misty`. |
| `misty dev env init\|check\|status\|describe\|set <NAME>` | Manages the private settings files. `set` reads the value from stdin. |
| `misty dev desktop dev [--route /path]` | Runs the app against the local server stack. |
| `misty dev mobile dev ios\|android [device]` | Builds the phone app in `misty/mobile`, opens it in the simulator or on the device you name, and keeps its dev server running on port 8090. iOS needs a Mac; Android needs its SDK and JDK 17. |
| `misty dev desktop clean [--apply]` | Lists misty's build output and caches; `--apply` removes them. |
| `misty dev desktop icons sync` | Makes every icon size from `desktop/src-tauri/icons/icon.icns`. |
| `misty dev server up\|status\|logs\|down\|url` | Runs the development stack in Docker: Postgres, the API, LiveKit and a Cloudflare tunnel, with misty.conf `[server]` and the provider files of `.env/server` in its environment and `MISTY_SERVER_VERSION` always set to the misty-server checkout's commit. LiveKit uses this Mac's local network address (`MISTY_DEV_LAN_IP`). The host ports are `MISTY_HOST_PORT` in `[server]`, `DB_PORT` in `database.env`, and `MISTY_LIVEKIT_TCP_PORT`, `MISTY_LIVEKIT_UDP_PORT` and `MISTY_LIVEKIT_TURN_UDP_PORT` in `livekit.env`. `up` makes the development keys first if any is missing. `up --gui` also opens the dashboard. |
| `misty dev server reports [--status open\|settled\|all] [--space <id>] [--limit <n>] [--before <number>]` | Shows what people reported, newest first, with who reported whom, the reason, their note and a copy of the message. That includes direct and group chats, which only the person running the server can see. It lists open reports, 20 at a time, and ends a full page with the command for the next one. |
| `misty dev server reports settle <report> actioned\|dismissed` | Records your decision on an open report. It can't be changed afterwards, and it doesn't delete the message or touch the person's account. |
| `misty dev server reports download <report> <file> [--output <path>]` | Saves a file from a reported message, readable only by you and never over another file. Nothing else about a report is written to disk. |
| `misty dev server r2 configure-cors [--apply]` | Shows the CORS rules for the bucket in `R2_BUCKET`, allowing the app's and development's fixed origins; `--apply` sets them through the Cloudflare API with `CLOUDFLARE_API_TOKEN`, on the account `R2_ENDPOINT` names. |
| `misty login --server <address>` | Signs this computer in to a Misty server by device sign-in: it shows a code to approve in Misty, then keeps the session in the system keychain, never in a file. |
| `misty logout [--server <address>]` | Signs that session out on the server and removes it from the keychain. |
| `misty dev server test [--isolated] [go test args]` | Runs the Go suite on a fresh test database in the development stack's Postgres, or with `--isolated` on a disposable container, split across jobs, as the hooks do. |
| `misty dev server goose <command>` | Runs goose on the server's migrations against the development database, on `[server]`'s `DB_PORT`, `DB_NAME` and `DB_MIGRATION_USER` with the password in `.env/server/database.env`, e.g. `up` or `status`. |
| `misty dev server stack-test` | Builds the API and tools images from the misty-server checkout, runs the production stack (`compose.yml`) on them against a fake Cloudflare API, with its own `[server]` values rather than misty.conf's and no ports of LiveKit's published, then removes everything it made, the images included. |
| `misty dev website dev` | Runs the website, whose docs are part of it at `/docs`, reading the misty-ui docs from the checkout beside it. |
| `misty dev check app\|scripts\|features\|server\|go-sizes\|website\|cli\|coverage\|all` | Runs a repository's checks. `coverage` runs misty's, misty-ui's, misty-website's and misty-server's tests with coverage, and misty's Rust tests when cargo-llvm-cov is installed, writing each report to its repository's `coverage` folder. `website` type-checks, lints, tests and builds the website with its docs, which also read the misty-ui docs, so a broken page in either fails it, then runs its browser tests. |
| `misty dev hook install` | Installs `pre-commit` and `pre-push` in misty, misty-server, misty-cloud, misty-website and misty-ui, and `commit-msg` in every checkout beside them, which holds each commit's subject to Conventional Commits with a scope (`fix(calls): …`). GitHub runs none of these checks: it builds misty-server's and misty-cloud's images, and checks misty and misty-ui for other projects' names. |
| `misty dev hook run <suite>…` | Runs the current repository's hook suites by hand, e.g. `frontend`, `phone` (misty's phone shell, checked for the iOS simulator), `go`, `web`, `test`, `fmt`, `clippy`, `runtime` (in misty), `docs` (in misty-ui), `secrets` or `all`. In misty-cloud, `go` vets and race-tests everything and builds the dashboard (misty-metrics). `MISTY_COMMIT_SECONDS=<n>` caps misty's commit checks for once. |
| `misty dev build` | Builds the app, step by step. |
| `misty dev release [--dry-run]` | Publishes a release, step by step: start it, build it, make it public. Each computer builds only its own system (Linux once on Intel and once on ARM). |

### Reports on a deployed server

The three `reports` commands use the development server unless you name another with `--ssh <host>`, such as
`misty dev server reports --ssh misty-vps`. The host is any your SSH configuration knows, and your user there must be able to
use Docker. The operator token stays on the server: a fixed script there reads it from the `misty_operator_token` volume
with a one-off `alpine` container, which Docker downloads the first time, and pipes it to `curl`. The token is never on a
command line, in a file or on your computer. A file you download comes straight from the server's storage over HTTPS.

The development server's token is `MISTY_OPERATOR_TOKEN` in `misty.env`, and its port `MISTY_HOST_PORT`.

## Settings

Secrets live in `.env` files only you can read; every other value a person or a machine sets lives in
`~/.misty/misty.conf`, in its section. The CLI exports a section into the environment before running what reads it,
unless the shell already sets a name, and `misty dev doctor` reports a value in the wrong place.

| Where | Holds |
| --- | --- |
| misty.conf `[server]` | What Misty itself decides: `MISTY_URL`, `MISTY_OWNER_EMAIL`, `MISTY_OPEN_SIGNUP`, `MISTY_EMAIL`, `MISTY_SIGNUP_LIMITS`, `MISTY_SPACE_LEVELS`, `MISTY_MIN_APP_VERSION`, `MISTY_HOST_PORT`, and in production `MISTY_API_IMAGE` and `MISTY_TOOLS_IMAGE`. Every name is required where it applies except `MISTY_OWNER_EMAIL`: without it, you claim the server with a one-time code. |
| `<root>/.env/server/` | One file per provider, holding everything about it: `cloudflare.env` (`CLOUDFLARE_API_TOKEN`; in development also `CLOUDFLARE_TUNNEL_TOKEN`, `R2_ENDPOINT`, `R2_BUCKET`; optionally `CLOUDFLARE_ANALYTICS_TOKEN`), `oauth.env` (`GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET`, both or neither), `apns.env` for phone notifications (optional: `APNS_TEAM_ID`, `APNS_KEY_ID`, `APNS_BUNDLE_ID`, `APNS_PRIVATE_KEY`), `mailjet.env` only while `MISTY_EMAIL=on` (`MAILJET_API_KEY`, `MAILJET_SECRET_KEY`, `MISTY_EMAIL_FROM`), `database.env` (`DB_NAME`, `DB_USER`, `DB_MIGRATION_USER`, in development `DB_PORT`, and the passwords), `livekit.env` (the three call ports and `LIVEKIT_API_SECRET`); in development also `storage.env` (`R2_ACCESS_KEY`, `R2_SECRET_KEY`), `observability.env` (`MISTY_METRICS_TOKEN`), and `misty.env` (`MISTY_PORT`, the API's port on the Docker network, which billing's URL uses too, and the keys) and `spaces.env`, the keys `misty dev setup server` and `misty dev server up` make once. `MISTY_ENV_DIR` names another folder. |
| `<root>/.env/client/` | The CLI's own `common.env`, `cloudflare.env` and `release.env`. |

`<root>` is the data folder `misty.conf` names (`misty.root`, `~/.misty/dev/default` when there is none). Misty reads
no other files there: `misty dev doctor` reports leftover ones in `.env/server/` and `.env/client/`.

When `misty dev setup server` first writes `database.env` and the development database's volume already exists,
it keeps the password that volume was made with (`misty`, or the one the file held before), and `misty dev doctor` notes it so
you can rotate it later.

misty-server's hooks test only the Go packages a change can affect (everything when it touches `go.mod`, migrations
or the test kit), split into 10 parts that run `MISTY_SERVER_HOOK_JOBS` at a time (3 unless set).

`misty dev env describe` lists every server setting and the file or misty.conf section it belongs in. Values are never printed.

## Releasing

Each system is built on its own computer: a Mac builds macOS (Apple silicon and Intel), signed and
notarized, a Windows computer builds Windows (x64 and arm64) as NSIS installers, signed when
`WINDOWS_CERTIFICATE_THUMBPRINT` is set, and a Linux computer builds Linux for its own CPU.
Every build carries the updater's own signature. A release that covers more than one system is started on one
computer and finished on the others.

## Release keys

The updater signing key lives in `~/.config/misty-release/`. Create it once, or check a restored
one against misty's `packaging/trust.json`:

```sh
node desktop/src-tauri/crates/misty-cli/scripts/releaseKeys.ts
```


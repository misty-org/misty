# The page runtime

The script Misty's agents use to read and act on a web page. Misty runs it in Chromium, in a script
world of its own that shares the page's DOM but not its JavaScript, so a page can neither see it nor
forge what it reads. Clicks and keys arrive as trusted input.

| Path | |
| --- | --- |
| [`crates/page-runtime`](crates/page-runtime) | The runtime (`ts/`, built into `js/`): accessibility snapshots with refs that survive actions, actions by ref, waits without model calls, page text. `src/` holds the steps and batches that drive it through a `PageHost`. |
| [`tests`](tests) | The runtime's tests, in jsdom. |

Run the tests from `harness/`:

```bash
npm install && npm test
```

After changing a script in `ts/`, build it into `js/`:

```bash
npm run build:page
```

Misty builds `crates/page-runtime` through a path dependency in `desktop/src-tauri/Cargo.toml`.

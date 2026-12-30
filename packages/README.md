# Packages

What the desktop app, the phone app and the agents host share. The JavaScript ones are private npm workspaces that a
root `npm ci` links. The Rust ones are workspaces of their own, each with its lockfile.

| Folder | What it is | Who uses it |
| --- | --- | --- |
| `docs/`, `sheets/`, `slides/` | The document engines: file formats, model, layout, drawing and editing | Everyone, through `office/` or WebAssembly |
| `office/` | Open documents: opening, editing, saving and drawing over the three engines | Desktop, agents host, phone |
| `canvas/` | The model of a page and a whiteboard, with the formula and spreadsheet blocks | Desktop, agents host |
| `fonts/` | The fonts the engines embed, with their licenses | All engines |
| `runtime/` | Live rooms, and the tools agents call | Desktop |
| `work/` | How turns, steps, plans, Bots, calls and settings are read. Nothing only one app has | Desktop, phone |
| `workflows/` | The blocks and the engine of Automations | Desktop, and bundled into the agents host |
| `session/` | Signing in, so that no token reaches JavaScript | Phone |
| `boards/`, `code/`, `terminal/` | Web pages that show the desktop's editors and terminal | Phone |
| `browser-harness/` | A typed client for Chromium's debugging protocol. Agents don't use it yet | Nothing yet |

## Why there are three document engines

Docs, Sheets and Slides began as separate projects, so each has its own package reader, model and undo. `NOTICE` says
where they came from. Code that all three need goes in `office/` or `fonts/`. Inside an engine, the crate names say what
each does: `-ooxml` and `-package` read files safely, `-model` holds the document, `-import` and `-export` convert it,
`-layout` and `-render` draw it, `-transaction` undoes changes, and `-wasm` is what the app calls.

## Building

- `npm run build:engines` builds the engines to WebAssembly into `../misty-ui`, whose builds are committed. Run it after
  changing an engine. It needs Rust's `wasm32-unknown-unknown` target and binaryen.
- `npm run build:workflows` bundles the workflow engine into the agents host.
- `node tasks/workflow_services.ts unpack <folder>` opens the packed services of Automations, and `pack` closes them.
- The phone's own builds are in [mobile/README.md](../mobile/README.md).

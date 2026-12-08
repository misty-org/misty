# Native editors, and retiring the app registry

Status: proposed on 2026-12-07, not built. It replaces [space-apps.md](space-apps.md) and
[live-rooms-for-every-app.md](live-rooms-for-every-app.md), which are not pursued: Misty stops installing third-party
apps, so apps no longer need to be enabled in a Space, pinned to a format or made collaborative one by one.

## 1. Why

The goal is a place where people and agents do work together. That work happens in documents, sheets, drawings and
sites that both can read and change. Today those editors are third-party apps installed from the registry, each with
its own look, its own version and, for 20 of the 25, no live editing at all. Making each one fit Misty is a project per
app, and the Craft apps (WordCraft, GridCraft, DeckCraft and others) describe themselves as alpha and draw their UI
with egui, so they can't look like Misty.

The new model is a small set of first-party **rooms**, each built on a well-used open-source base, with Misty's own UI
(`@misty/ui`), live editing through Yjs, and one set of agent tools per kind of document. Nothing is installed, and
nothing is embedded.

## 2. The rooms

| Room | Base | License | Stars | Why it fits agents | Live editing |
| --- | --- | --- | --- | --- | --- |
| Docs | [Tiptap](https://github.com/ueberdosis/tiptap) | MIT | 39k | Structured text an agent reads and edits | Tiptap's Yjs packages are installed but no editor uses them yet |
| Sheets | [Univer](https://github.com/dream-num/univer) (Sheets only) | Apache-2.0 | 33k | Cells and formulas are structured data | Our work: Univer's sync is commercial |
| Drawings | [Excalidraw](https://github.com/excalidraw/excalidraw) | MIT | 137k | Its element JSON is easy for models to write | Yes, over Yjs |
| Sites | [Puck](https://github.com/puckeditor/puck) | MIT | 14k | A JSON tree of components with a schema | Our work: page JSON in a Yjs map |

**Coming soon cards, no editor yet:**

- **Slides.** Nothing production-ready and permissive exists to adopt, so it is built later by us. Univer's Slides is
  commercial and DeckCraft calls itself early development.
- **Video.** [OpenCut](https://github.com/OpenCut-app/OpenCut) (MIT, 100k stars) is being rewritten, and the rewrite
  promises an MCP server and headless rendering, which fit agents. Its working version is the frozen
  [opencut-classic](https://github.com/opencut-app/opencut-classic). We revisit when the rewrite ships.

**Not building:** Forms, Maps, Markdown as its own room, Apps Script, and a PDF room. Misty's own plain PDF viewing
stays as it is wherever it already lives (§5 checks this).

## 3. Rules every room follows

1. **Misty's UI.** Toolbars, menus, panels and dialogs come from `@misty/ui`. A base that can't be restyled that way is
   used only for its engine.
2. **Live by default.** A room's document is a Yjs document in a live room, keyed to the artifact as today
   (`sealed:<fileId>`), relayed as sealed bytes by the server.
3. **One set of agent tools per kind of document**, named as the SDK's categories already are: `text_*` for Docs,
   `table_*` for Sheets, `canvas_*` for Drawings. An agent's edit goes in under its own name and pointer
   (`joinAsAgent`) and stays out of a person's undo.
4. **Files in, files out.** Each room opens and saves a Misty artifact. Opening and saving Word, Excel or PowerPoint
   files is not in this plan.

## 4. Each room

### Docs

Tiptap 3 is already Misty's rich text editor: the task editor (`TaskTextEditor`) has its schema, markdown in and out, the
selection toolbar, the `/` block menu and images. Its Yjs collaboration packages are installed, and the schema has a
`collaborative` option that turns Tiptap's own undo off, but **no editor uses them yet**. Live editing is still to build.

- **A Docs artifact is a Markdown file** (`.md`). Agents already read and write Markdown, existing files show up as
  documents, and nothing new is invented.
- **Slice 1 (built):** "Open in Docs" on a Markdown artifact opens the task editor's rich text. Changes save themselves
  as new artifact versions. When another person or an agent saves a newer version, it arrives in the open document with
  a notice naming who wrote it, or, if you have unsaved edits, a notice offering to load theirs.
- **Slice 2 (built, untested):**
  - A document is a page in a tab (`/spaces/:id/docs/:artifactId`, `DocsPage`), not an overlay. **New document** on the
    Artifacts page makes `Untitled document.md` in the Space's first Project and opens it.
  - In a Project the document is live: `docs_room.ts` opens the file's sealed room (`sealed:<fileId>`, the same room an
    app would join) with the text as a `Y.XmlFragment` ("content"), which Tiptap's Collaboration and CollaborationCaret
    bind to, so people's typing and named cursors show as they happen. This host is the room's "app": it loads the file's
    Markdown into the fragment (once, by the room's writer) and writes the fragment back out as Markdown whenever the
    room saves. Without a Project, or if the room can't be reached, it is one person's copy saving versions as before.
  - An agent that writes the file (not the room) arrives as a notice with "Show their version", which replaces the
    document for everyone in the room. It is not typing.
- **Slice 3 (built, untested): agents typing.** Misty offers agents three tools for a Space, `app.docs.read`,
  `app.docs.edit` (find and replace a passage) and `app.docs.append` (Markdown at the end), registered the way an app
  that isn't open offers its "standby" tools (`use_docs_tools.ts`). Each call opens the document's room, and an edit joins
  it as the agent (`agent_typist.ts`): a second client of the room's document with its own editor, awareness name and
  cursor, so a person with the document open sees the old words go and the new ones typed in under the agent's name,
  and it never enters their undo. The agent leaves a moment after it finishes.
  - Limits of the first cut: `find` must sit inside one paragraph, heading or list item and match exactly; replacement
    text is typed as plain text (no inline Markdown); `append` types headings and paragraphs and drops lists, tables and
    code in whole. The version the room saves is attributed to the person who is the room's writer, not the agent.
- Not in the first version: page layout and print, comments, tracked changes.

### Drawings

Excalidraw as a React component, over Yjs. The SDK already has `bindExcalidraw`, which keeps the board and a room in
step and draws everyone's pointer. Excalidraw's toolbar and hand-drawn style are its own and can't be fully replaced, so
this is the one room that keeps a third party's look. We theme what its options allow, and revisit if it feels wrong.

- `canvas_read`, `canvas_add`, `canvas_change`, `canvas_remove` and `canvas_undo`.
- It replaces the registry's Excalidraw, draw.io and Mermaid editor apps. Existing `.excalidraw` files open in it.

### Sheets

Univer's open-source packages cover Sheets and Docs only. Slides, charts, pivot tables, real-time collaboration, history
and Excel file conversion are its commercial parts.

**Spike first, before any other Sheets work:**

1. Can Univer's engine and renderer run with our own toolbar and menus, using its headless operations and leaving out
   its UI plugins? If not, how far can its `themes` package take its UI toward `@misty/ui`?
2. Univer's edits are commands that produce mutations, which its paid server orders with operational transformation. Can
   we carry those mutations over our relay, ordered by the server, without OT, and converge for two people editing at
   once? If not, a cell map in Yjs (cells by address) is the fallback, with Univer reduced to rendering and formulas.
3. What does Univer's open-source formula coverage lack against what people expect?

The outcome is one written choice. If both answers are poor, Sheets becomes our own grid with the MIT
`fast-formula-parser` and `formulajs`, and we say so before starting.

- `table_read`, `table_write`, `table_add`, `table_remove` and `table_undo`.
- Not in the first version: charts, pivot tables, Excel file import and export.

### Sites

Puck renders a page from JSON: a tree of `{ type, props }` blocks, each type being a React component Misty registers.
Sites are built mostly by agents, so the JSON and its schema are the product, and the visual editor is for review and
small fixes.

- **A site kit** in `@misty/ui`: page-level components (hero, section, feature grid, pricing, footer and so on) on the
  same design tokens. We don't expose the app's panels and menus. Each component has a Puck field schema.
- **The config is the agent's catalog.** The kit's config lists the components and each one's props. An agent reads it
  and writes JSON; a page that names an unknown component or a bad prop is refused before it is saved. Tools:
  `site_read`, `site_add`, `site_change`, `site_remove`, `site_undo`, and `site_publish`.
- **Hosting.** Publishing renders the JSON with Puck's `Render` to static pages and serves them from Misty. Where they
  are served, on what domain, and whether a Space can have its own domain are open (§8).
- **Live editing.** The page JSON sits in a Yjs map, one entry per block by id, edited with `bindStore`.

## 5. Retiring the registry

**Decided and done in `misty`:** the registry, Explore and third-party apps are removed outright. Nothing is bundled in
their place.

- **Engines.** Misty never downloads, installs, updates or removes an engine. A missing engine shows "Get it", which opens
  the maker's own download page; Misty then finds the CLI on `PATH` or in `~/.misty/shared/engines/<id>/bin`. There is no
  `engines.env` and no engine catalog.
- **Connectors and MCP servers.** Misty bundles none and installs none. Each engine manages its own; kit installs leave
  those items to the engine. The bundled MCP directory (`direct/catalog.json`, its generator and the registry search) is
  removed; "Connect an app" now takes an address and lists what is already connected.
- **Removed from the app:** the Explore page and its entry points, the registry client (`src-tauri/features/registry`,
  `src/native/registry.ts`, `src/shared/registry/`), the installed-apps store, app bundles, app servers, the app scheme
  and logo cache, the in-window app pages and their permission prompts, the settings "apps" area, and the
  `registry_shards` / `registry_installs` tables (dropped by a migration).
- **Kept on purpose:** what Docs and the agent tools use: `src/features/spaces/apps` (sealed rooms, standby tool
  serving), `src-tauri/features/apps/{mcp,permissions,manifest,agent_files,commands}` and the `apps_list` / `app_tools` /
  `app_call` gateway, which now serves only first-party rooms such as `docs`.
- **Still to do outside `misty`:** archive the `misty-registry` repository, shrink the SDK (§6), the `misty-server`
  `apps.manage` permission, and the website pages (`using-misty/explore-and-apps`, the registry pages).

**Goes with the apps:** the 25 entries, their builds and integrations, `tried.json`, and the apps' signing and shipping
scripts. That includes the Craft apps, CyberChef, IT-Tools, BeepBox, Moku, draw.io, the Mermaid and three.js editors,
and the PDF viewers. We lose these on purpose.

**Existing user data.** An artifact made in a removed app must still open. Before deletion we list which file types the
25 apps handled, map `.excalidraw` and `.drawio`-style drawings and text files to the new rooms, and for anything with no
room show a clear message rather than a blank window. PDF files keep opening in whatever Misty uses for plain viewing
today; we check that it doesn't depend on the registry's PDF.js app.

## 6. The SDK: shrink it, don't delete it

Misty itself imports from `@misty/sdk` (a `file:` dependency): the live-room transport and sealed rooms
(`spaces/apps/room_transport.ts`, `sealed_rooms.ts`, `space_rooms.ts`), `Identity` and `CLOSE_CODES` from its root, and
`@misty/sdk/mcp-apps` for the connected-app view that shows MCP apps for connectors. The rooms need the same pieces:
`bindStore`, `trustIdentity`, `joinAsAgent` and the category tool specs. So the SDK is not only for registry apps.

| Keep | Remove |
| --- | --- |
| Room transport, sealed rooms, identity, awareness | The app manifest, its checker (`misty-sdk check`) and `kit/INTEGRATE.md` |
| `bindStore`, `trustIdentity`, `joinAsAgent` | `integration`, `standard` and the page-tool machinery for driving third-party pages |
| Category tool specs (`text`, `canvas`, `table`), as the agents' vocabulary | `craft` and the per-app helpers (`beepboxTimeline`, `pdfText`, `bindMonacoModel`) |
| `mcp-apps` host support | The third-party developer docs and the "outside Misty" use |

Later, once the kept pieces are used only by Misty, they can move into the app as an internal package and the SDK repo can
be archived. That is a second step, not part of this plan. Before removing anything, a dependency pass over `misty`,
`misty-server` and `misty-website` lists every import of the removed parts. I only checked Misty's imports by name here.

## 7. Order of work

1. **Docs.** Promote the task editor; text tools. First, because it is mostly built.
2. **Drawings.** Excalidraw native, with live rooms and canvas tools. Replaces three registry apps.
3. **Sites.** Site kit, config, tools, publish and hosting.
4. **Sheets.** The spike, then the chosen route.
5. **Coming soon cards** for Slides and Video, in the new-artifact menu.
6. **Retire the registry's apps** once Docs and Drawings cover what they replace, with the data check in §5.
7. **Shrink the SDK** and rewrite the docs that mention apps, the registry and Explore.

The registry repository can be archived once step 6 is confirmed. The
`AGENTS.md` bullets about installed apps change in steps 6 and 7.

## 8. Decisions needed

1. **Engines and connectors** (decided): Misty bundles and downloads neither; engines are installed by the user from the maker's site, and the registry is archived.
2. **Sites hosting.** Where published sites are served, on what address, and whether a Space can use its own domain.
3. **Sheets**, decided by the spike.
4. **Excalidraw's look.** Accept its own toolbar for now, or replace it with a custom one on Konva later.

## 9. How we prove it

- **Convergence tests.** Per room, two or three headless peers on one Yjs document, random edits in every order, all
  peers end with the same document. One harness, with a generator of edits per room.
- **Agent tests.** An agent's edit through each room's tools lands under its own name, is out of a person's undo, and a
  bad site JSON is refused.
- **Two-computer run** per room: two Misty instances, one Space, both edit the same artifact, each sees the other's
  change. Recorded.
- **Hosting.** A published site renders the same from static files as in the editor.
- **No stray references.** After step 6 and 7, searches for the removed names in all four repos come up empty, and an engine installed by hand is found with no network call to Misty or a registry.

## 10. Not in this

- Slides and Video editors. Only their cards.
- Word, Excel and PowerPoint file import and export.
- Third-party apps in any form.
- A new sync system. Rooms stay Yjs, relayed as sealed bytes.

# Live rooms for every registry app

Status: proposed on 2026-12-07, not built. **Not pursued: replaced by [native-editors.md](native-editors.md).** Original status: proposed on 2026-12-07, not built. It is the prerequisite for [Space apps](space-apps.md), which treats every
app as collaborative and gives each release a `room_format`.

## 1. Where things stand

Of the 25 apps in `misty-registry/apps/`, 5 declare live collaboration and 20 do not.

| Declares it | Apps |
| --- | --- |
| `"collab": "room"` (the app binds its editor itself) | excalidraw |
| `"collab": "integration"` (an integration binds it) | drawio, mermaid-live-editor, pdfjs, threejs-editor |
| Nothing | the 20 below |

The 20 split into three families, and the family decides how hard the work is:

- **Craft engine, 15 apps** (`integration_shared: "craft"`): cadcraft, deckcraft, designcraft, effectcraft, figcraft,
  filmcraft, gridcraft, lightcraft, materialcraft, pdfcraft, photocraft, soundcraft, texturecraft, vectorcraft,
  wordcraft. These are written in pure Rust and run in the page as WebAssembly. Their document lives in the Rust
  engine, not in the page, and every action is a numbered command (WordCraft has 422). Misty drives them through
  `page.request(method, params)` and opens and saves them as whole files (docx, xlsx, png, mp4…) in
  `@misty/sdk/craft`. There is no editor in the page for a Yjs binding such as `y-prosemirror` to attach to.
- **Other JavaScript apps with a document, 1 app**: beepbox (a song as JSON, timeline category).
- **Apps with no shared document, 4 apps**: cyberchef, it-tools, moku, craft-anything (category `tools`).

What exists to build on: `bindStore` (objects by id in a Yjs map, with undo and presence), `bindMonacoModel`,
`bindExcalidraw`, `trustIdentity`, `joinAsAgent`, and `bindOpenFile`/`live` on `defineIntegration`
(`misty-sdk/docs/bindings.md`). All of it assumes the app's model can be read and changed from JavaScript with change
events. The Craft engine is the one family where that is not yet true.

## 2. What done means for one app

An app is done when all of these hold, and each has a test:

1. Its manifest declares `collab` and its registry entry has a `room_format` (Space apps §3).
2. **Convergence.** Two peers apply different edits at the same time, in any order, including while one is offline,
   and end with the same document.
3. **People.** Others' cursors and selections show under Misty's identity (`trustIdentity`), and a cursor nobody
   vouched for is dropped.
4. **Agents.** An agent's edit goes through `joinAsAgent`, lands under the agent's name, and is out of the person's
   undo. One person's undo never takes back another's work.
5. **Files.** A save writes one consistent version of the artifact from the room's state, and opening the saved file
   in a new room gives the same document.
6. **Fallback.** Where rooms are unavailable (an older Misty, no `rooms` permission), the app behaves as it does
   today: each save is a new version, the newest winning.

## 3. The Craft engine: decide the strategy first

Fifteen apps depend on one decision, so it comes before any of them. There are three ways to make an engine that owns
its own document collaborative, and none is known to work yet:

- **A. Replay commands.** Record each command (`id`, params) a person runs and replay it on every peer, in a shared
  order. It needs no engine changes, but two people typing at the same place diverge unless the commands are
  transformed against each other, and many commands depend on the selection or the caret. It can work for apps whose
  commands name objects by id (canvas, scene, table) and is wrong for rich text.
- **B. A change feed from the engine.** The engine reports each edit as a small, id-addressed change, and accepts
  changes from outside, so Misty can map them onto a Yjs map with `bindStore`. It needs an engine change in each
  app's upstream, but the apps keep their own rendering.
- **C. A CRDT inside the engine.** The engine keeps the shared part of its document in [Yrs](https://github.com/y-crdt/y-crdt),
  the Rust implementation of Yjs. The app then speaks the same wire format as the room and joins it directly. It is the
  most work and the only one that makes rich text safe.

**Spike (before anything else in this family).** Take GridCraft, the Craft app with the simplest model (cells by
address), and try B and C against the convergence test in §2. Read WordCraft's `crates/engine` (its session and
history) to see what a change feed would cost. The result is one written choice, per document category, that the other
apps follow.

The Craft apps belong to a third party (`storytold`), so we can't assume an upstream change lands. They are Apache-2.0,
and the registry already patches what it builds (`builds/craft-anything/patches/01-page-api.patch` exposes an
interface the release lacks), so there are three ways in, from least to most cost:

1. **Patch in the registry build recipe.** A small patch that exposes a change feed and accepts changes, kept the way
   the page-api patch is. It fits strategies A and B for apps whose model is objects by id, and the patch must stay
   small enough to carry across upstream releases.
2. **Offer the change upstream.** Propose the change feed (or Yrs) to the maker, starting with GridCraft. If they take
   it, the patch goes away. Misty doesn't wait on the answer.
3. **Fork.** Build the registry from our own fork of the engine. Needed only for strategy C (rich text and pixels), and
   it means merging upstream's releases from then on. It is the one choice that needs a decision from you.

Every patch or fork is listed in the registry entry, since the registry's rule is that each entry pins the maker's own
release by checksum.

## 4. Order and size

Size is relative effort once the strategy is known, not a time estimate. "Binding" means the part that is new work.

| # | App | Family and category | Binding | Size | Why here |
| --- | --- | --- | --- | --- | --- |
| 1 | beepbox | JavaScript, timeline | Song JSON as `bindStore` entries (channels, patterns, bars); `beepboxTimeline` already reads it | S–M | A JavaScript app with a plain data model. It proves the non-Craft path and the test harness without the engine question |
| 2 | gridcraft | Craft, table | Cells keyed by address, row and column ids so inserts don't shift others' edits | M | Simplest Craft model. It is the spike's subject |
| 3 | vectorcraft, figcraft, designcraft, deckcraft | Craft, canvas | Objects by id, as `bindStore` does for Excalidraw | M each, after the first | Objects already have ids. Three of the four need only the pattern from the first |
| 4 | cadcraft, materialcraft | Craft, scene | Objects in a hierarchy with transforms | M each | Same shape as canvas, with parent links to keep consistent |
| 5 | pdfcraft | Craft, pages | Annotations and form fields by id on top of a read-only page layer | M | Pages stay fixed. Compare with how pdfjs does it today |
| 6 | cyberchef, it-tools, moku, craft-anything | No shared document | A shared state map for inputs and settings, plus presence | S each | Needs a decision on what "live" means (§6) |
| 7 | soundcraft, filmcraft, effectcraft | Craft, timeline | Clips and tracks by id. Media files stay out of the room and are referenced | L | Large assets and render state |
| 8 | photocraft, texturecraft, lightcraft | Craft, image | Layers and adjustments by id. Pixels sync per layer in tiles | L | Painting by two people on one layer has no clean merge |
| 9 | wordcraft | Craft, text | Rich text with styles, lists, tables, comments and tracked changes | L | Hardest merge: ordered text with formatting and structure. Needs strategy C, or a very careful B |

Why WordCraft is last: it is the app people will most want to see, and it is the hardest, because concurrent typing
in rich text needs a real CRDT. For a demo of live collaboration that doesn't wait on it, use Excalidraw (it already
works) or BeepBox (step 1).

## 5. How we prove it

- **A shared convergence harness** in `misty-sdk`: two or three headless peers on one Yjs document, a random
  sequence of edits per app model, merged in every order, with a check that all peers hold the same document. Each app
  adds a generator of its own edits. It replaces the need to open two windows to test a merge.
- **A bound-app test per app** for §2 items 3 to 6: awareness, the agent's name and out-of-undo edits, save then reopen,
  and the fallback.
- **A two-computer run** for each app before it is marked done: two Misty instances, one Space, both open the same
  artifact, both edit, and each sees the other's change. Recorded.
- **Registry gate.** `npm run validate` fails an entry with no `collab`, and `tried.json` records the run per engine
  as it does now.

## 6. Decisions needed

1. **Craft strategy** (§3): the spike picks replay, change feed or CRDT. Separately, whether we will carry a fork of the
   engine for WordCraft and the image apps if they need one. Until then they stay last and unscheduled.
2. **What "live" means for the four apps without a document.** Options: a shared state map (the recipe and input in
   CyberChef, the tool's fields in IT-Tools), presence only (who is here), or declare them out of scope and let
   `room_format` be optional for `tools`. This changes Space apps §3, where every app has a `room_format`.
3. **Does pixel painting need to be live?** For the three image apps, a lighter first version shares layers,
   adjustments and presence, and paints last-write-wins per layer. Full simultaneous painting is a later step.

## 7. Not in this

- Making apps outside the registry collaborative.
- A different sync system. Rooms stay Yjs, relayed as sealed bytes, as today.
- The Space apps work itself (enable and disable, compatibility ids, the room gate), which is in
  [space-apps.md](space-apps.md).

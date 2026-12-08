# Space apps: installed on the computer, enabled in a Space

Status: proposed on 2026-12-07 and revised the same day, not built. **Not pursued: replaced by [native-editors.md](native-editors.md).** Original status: proposed on 2026-12-07 and revised the same day, not built. It changes one decision in `AGENTS.md`: "Apps
are installed on the person's computer, never in a Space … the server keeps no list of apps." Installing stays local.
A Space now also keeps a list of the apps it uses, each on one room-compatibility id. `AGENTS.md` is rewritten to
match as part of the work (§8).

## 1. Why

Co-editing already works without a Space knowing about apps. A live room is keyed to the artifact
(`sealed:<fileId>`, `spaces/apps/sealed_rooms.ts`), so two members of a Project who both have the same app
installed land in the same sealed room when they open the same artifact, and the server only relays sealed bytes.
What is missing is a shared idea of which apps the Space uses:

1. **Nobody knows what to open.** Ana makes a drawing in Excalidraw. Ben doesn't have Excalidraw, sees an artifact
   he can't open, and gets no prompt to get the app it needs.
2. **Versions drift.** Each person updates apps on their own. Two people on releases whose documents differ share
   one room and can corrupt each other's edits. This is the most serious gap, since it breaks collaboration rather
   than just slowing it down.
3. **Nobody governs what touches the Space's content.** Any member can open the Space's artifacts in any app they
   install. `apps.manage` is in the server's retired permissions.
4. **Agents can't count on an app.** A teammate's run may need an app's tools on a computer that doesn't have it.

## 2. What Misty is after this

The model follows how a Discord server uses apps: an admin enables an app once, and members just use it. It differs
in one way: an app's code runs on each person's own computer, so each person still approves its permissions.

- **Installed on the computer.** An app's bundle, its servers (`apps/servers.rs`) and the permissions the person
  approved stay in `installed_apps` in `misty.db`, as today. Code runs only where a person chose to get it.
- **Enabled in a Space.** A Space keeps a list of its apps on its server: each app's registry id, the room
  compatibility id it is on, who enabled it and when. The list is the Space's, the same for every member.
- **Matched to the Space.** A computer opens an enabled app at the newest release whose compatibility id is the
  Space's. A person never picks a version, and neither does an admin for ordinary releases.
- **Updated on its own.** A release with the same compatibility id installs quietly everywhere. Only a release that
  changes the document format needs a person: an admin approves the move once (§3).
- **The person still approves.** Enabling an app in a Space never installs it on anyone's computer or grants it
  anything there. Each person gets it and approves its permissions themselves the first time they open it.

## 3. Compatibility ids

Every app in the registry has live rooms, so every release carries `room_format`, a short id for the document
format its rooms speak, such as `"v3"`. Two releases with the same `room_format` can share one room. It is a
different thing from a room's key (`sealed:<fileId>`), which says which document, not which format.

- **Same `room_format`** (almost every release): the registry's newest release is installed automatically on every
  computer that has the app. The room gate admits everyone, even while people are briefly on different patch
  releases.
- **New `room_format`** (rare, a format change): the Space stays on its current id and keeps running the old release.
  `space_apps` gets a pending upgrade (`pending_compat`). An admin with `apps.enable` approves it in the Space's
  Apps preferences. Then the Space's `compat` moves to the new id, computers fetch the matching release, and the
  gate admits only the new id. An app that needs to migrate documents does it when the first writer opens them.
- **Joining late.** A computer asks the Space for its `compat` and installs the newest release with that id, not the
  registry's newest. A new member can join a Space that hasn't upgraded yet.

## 4. The registry (misty-registry)

The registry today pins one release per app by checksum, and `npm run refresh` replaces it. Matching a Space needs
older releases to stay available.

- **Release history.** An entry lists its recent releases, each with `version`, `checksum` and `room_format`. `refresh`
  appends a release instead of overwriting the pin. The index stays signed, and each release is still checked
  against its checksum before it runs.
- **`room_format` per release.** Every release has one, set by a maintainer in the pull request. Changing it is what
  starts the Space's pending upgrade. `npm run validate` requires it on every app.
- **Every app collaborates first.** Today 5 of 25 apps declare live collaboration (`excalidraw` through the room
  binding, and `drawio`, `mermaid-live-editor`, `pdfjs` and `threejs-editor` through an integration). The other 20,
  including `wordcraft`, must gain a live-room binding before they can be enabled in a Space, and `validate` refuses
  an entry that has none.
- **Releases stay fetchable** while any listed release uses them. Retiring a release that a Space is still on needs
  the Spaces' upgrade first, so retiring is a maintainer step, not part of `refresh`.

## 5. The server

- A table `space_apps`: `space_id`, `app_id` (registry id), `compat`, `pending_compat`, `enabled_by`, `enabled_at`,
  `updated_at`. One row per app in a Space. Every app has a `compat`.
- A Space permission `apps.enable` (out of the retired list, under a new name) to enable, disable and approve an
  upgrade. Owners hold it by default; moderators may be given it in Roles and access.
- Routes: list a Space's apps (any member), enable, disable, approve an upgrade (`apps.enable`), and report a
  pending upgrade (any member's computer, which sees a newer registry `room_format`). Each change is pushed over the
  realtime connection (`space.apps.changed`), never polled.
- Live rooms admit a member only at the room's `compat`: the join carries it, and the collab gate
  (`internal/collab/admit`) refuses any other with `app_compat_mismatch`.
- Disabling an app closes its live rooms with a message. The Space's artifacts stay and open read-only with "This
  Space no longer uses this app".
- The server stores only the registry id and the two compat ids. It never fetches, hosts or checks app bundles.

## 6. The app

- **Opening.** Opening an artifact, or an app from Search, in a Space reads the Space's list first:
  - enabled and installed at a release with the Space's `compat`: opens as today;
  - enabled but not installed: the app's `StoreDetails` with Get, then its permission approval, then it opens, at
    the newest release with the Space's `compat`;
  - installed at a release with another `compat`: Misty fetches the matching release beside the one it has
    (`apps/installed.rs` keeps one bundle per release in use) and opens that one;
  - not enabled: a person with `apps.enable` sees Enable in this Space; anyone else sees that the Space doesn't use
    this app.
- **Updates.** Auto-update installs the newest release with the same `compat`. A release with a new `compat`
  installs only once the Space has moved to it. A computer that sees one tells the server (`pending_compat`).
- **Cleanup.** Bundles for releases no enabled Space is on are pruned after an update.
- **Search.** With nothing typed, the grid shows the Space's enabled apps after Misty's own, each marked when it
  isn't on this computer yet, then the person's other installed apps.
- **Explore.** An app's details add Enable in this Space and Disable for a person with `apps.enable`, and show
  which of their Spaces use it.
- **Space Preferences.** A new Apps page lists the Space's apps, one banner per pending upgrade ("Excalidraw needs
  a format upgrade") with a single Upgrade button, and Disable (asking first).
- **Agents.** `apps_list` returns the Space's enabled apps with whether each is installed here. A run that needs one
  that isn't asks the person to get it, as an engine that isn't ready does.

## 7. The SDK

- `hello` adds the Space's `compat` for the app (`app.room_format`), so an app can say when it isn't running a release the
  Space accepts.
- `room()` sends the running release's `room_format` with the join, and the bridge surfaces `app_compat_mismatch` as its
  own error, so an app can tell the person to update rather than failing quietly.

## 8. Moving over

- On the first launch after the update, no Space has any apps enabled. A member with `apps.enable` who opens an app
  they already have in a Space is offered Enable in this Space, on the `room_format` of the release they have.
- Rooms opened before the update have no `compat` and are admitted until their next writer saves, after which the
  Space's `compat` applies.
- Releases already in the registry get a `room_format` in the same change that adds release history.

## 9. Docs to rewrite

- `AGENTS.md`: the apps bullet (installed on the computer, enabled in a Space, matched to its compat id, the server
  keeps the Space's list and nothing else about apps), the Search bullet (the Space's apps first) and roles and
  access (`apps.enable`).
- `@misty/ui`'s `DESIGN.md`: Search's grid and Explore's details.
- misty-registry: the docs on how the registry works and on adding an app (release history, `room_format`).
- misty-sdk: `docs/live-rooms.md` and `docs/protocol.md` for `app.room_format` in `hello` and on joins.
- misty-website: the docs pages about apps and Spaces.

## 10. Build order

1. **Registry**: release history, `room_format`, validation, and the `room_format` of every current release.
   In parallel and before any of those apps can be enabled: a live-room binding for each of the 20 apps that has
   none (see `misty-sdk/docs/integrating-apps.md`). It is the largest piece of work here and gets its own plan.
2. **Server**: `space_apps`, `apps.enable`, the routes, the realtime event and the room gate.
3. **App and SDK**: opening and matching, auto-update and cleanup, the Apps preferences page, `app.room_format` and
   `app_compat_mismatch`.
4. **Docs**: §9, starting with `AGENTS.md`.

## 11. Not in this

- Installing apps automatically for everyone in a Space.
- Apps from outside the registry, which stay unoffered.
- Per-Project app lists. A Project's artifacts open in the Space's apps.
- Picking an exact release per Space. A Space is on a compatibility id, and Misty chooses the release.

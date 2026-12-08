# Space apps: installed on the computer, enabled in a Space

Status: proposed on 2026-12-07, not built. It changes one decision in `AGENTS.md`: "Apps are installed on the
person's computer, never in a Space … the server keeps no list of apps." Installing stays local. A Space now also
keeps a list of the apps it uses, each pinned to one release. `AGENTS.md` is rewritten to match as part of the work
(§7).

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

- **Installed on the computer.** An app's bundle, its servers (`apps/servers.rs`) and the permissions the person
  approved stay in `installed_apps` in `misty.db`, as today. Code runs only where a person chose to get it.
- **Enabled in a Space.** A Space keeps a list of its apps on its server: each app's registry id, the release it is
  pinned to (version and checksum from the registry), who enabled it and when. The list is the Space's, the same
  for every member.
- **Pinned together.** Everyone in a Space opens an enabled app at the Space's pinned release. Updating the pin
  moves the whole Space at once.
- **The person still approves.** Enabling an app in a Space never installs it on anyone's computer or grants it
  anything there. Each person gets it and approves its permissions themselves the first time they open it.

## 3. The server

- A table `space_apps`: `space_id`, `app_id` (registry id), `version`, `checksum`, `enabled_by`, `enabled_at`,
  `updated_at`. One row per app in a Space.
- A Space permission `apps.enable` (out of the retired list, under a new name) to enable, disable and repin apps.
  Owners hold it by default; moderators may be given it in Roles and access.
- Routes: list a Space's apps (any member), enable, repin, disable (`apps.enable`). Each change is pushed over the
  realtime connection (`space.apps.changed`), never polled.
- Live rooms admit a member only at the room's pinned release: an app's room carries the version it was opened
  at, and the collab gate (`internal/collab/admit`) refuses a join at any other version with `app_version_mismatch`.
- The server stores only the registry id, version and checksum. It never fetches, hosts or checks app bundles.

## 4. The app

- **Opening.** Opening an artifact, or an app from Search, in a Space reads the Space's list first:
  - enabled and installed at the pinned release: opens as today;
  - enabled but not installed: the app's `StoreDetails` with Get, then its permission approval, then it opens;
  - installed at another release: Misty fetches the pinned release beside the one it has (`apps/installed.rs`
    keeps one bundle per version in use) and opens that one;
  - not enabled: a person with `apps.enable` sees Enable in this Space; anyone else sees that the Space doesn't use
    this app.
- **Search.** With nothing typed, the grid shows the Space's enabled apps after Misty's own, each marked when it
  isn't on this computer yet, then the person's other installed apps.
- **Explore.** An app's details add Enable in this Space and Disable for a person with `apps.enable`, and show
  which of their Spaces use it. Updating an app in Explore updates this computer; repinning in a Space is a separate
  action in the Space's Preferences.
- **Space Preferences.** A new Apps page lists the Space's apps with their pinned release, Update pin when the
  registry has a newer one, and Disable (asking first).
- **Agents.** `apps_list` returns the Space's enabled apps with whether each is installed here. A run that needs one
  that isn't asks the person to get it, as an engine that isn't ready does.

## 5. The SDK

- `hello` adds the Space's pinned version for the app (`app.version`), so an app can say when it isn't running the
  release its Space uses.
- `room()` sends the running version with the join, and the bridge surfaces `app_version_mismatch` as its own
  error, so an app can tell the person to update rather than failing quietly.

## 6. Moving over

- On the first launch after the update, no Space has any apps enabled. A member with `apps.enable` who opens an app
  they already have in a Space is offered Enable in this Space, pinned to the version they have.
- Rooms opened before the update have no version and are admitted until their next writer saves a version, after
  which the pin applies.

## 7. Docs to rewrite

- `AGENTS.md`: the apps bullet (installed on the computer, enabled and pinned in a Space, the server keeps the
  Space's list and nothing else about apps), the Search bullet (the Space's apps first) and roles and access
  (`apps.enable`).
- `@misty/ui`'s `DESIGN.md`: Search's grid and Explore's details.
- misty-sdk: `docs/live-rooms.md` and `docs/protocol.md` for the version in `hello` and on joins.
- misty-website: the docs pages about apps and Spaces.

## 8. Not in this

- Installing apps automatically for everyone in a Space.
- Apps from outside the registry, which stay unoffered.
- Per-Project app lists. A Project's artifacts open in the Space's apps.

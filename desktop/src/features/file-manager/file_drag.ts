import { notify, tabSwitchScope } from "@misty/ui";
import { disk } from "@/features/files";
import {
  folderOf,
  landingOf,
  localPath,
  sameHome,
  spotOf,
  type FileItem,
  type FilesPlace,
  type Spot,
} from "./model";
import type { Op } from "./cloud_moves";
import { messageOf } from "./format";
import { isMac } from "./key_labels";
import { sourceOf } from "./sources";
import { openRemote } from "./sources/remote_source";

let held: FileItem[] = [];

let commandHeld = false;
let following = false;
function followCommand() {
  commandHeld = false;
  if (following) return;
  following = true;
  const note = (event: KeyboardEvent | PointerEvent) => {
    commandHeld = event.metaKey;
  };
  for (const type of ["keydown", "keyup", "pointermove"] as const)
    window.addEventListener(type, note, true);
}

/** What a drag to another drive, computer or storage place does: ⌘ makes it move, as in Finder. */
export const dragAcross = (): Op => (isMac && commandHeld ? "move" : "copy");

export function carryFiles(items: FileItem[]): Record<string, string> {
  held = items;
  followCommand();
  return { [tabSwitchScope]: "" };
}

export function dragOut(ids: ReadonlyArray<string>, shown: ReadonlyMap<string, FileItem>) {
  const items = draggedItems(ids, shown).filter((item) => !sourceOf(item).inTrash);
  void Promise.all(
    items.map(
      (item) =>
        localPath(item) ??
        (item.source.kind === "source" && !item.folder ? openRemote(item) : null),
    ),
  )
    .then((paths) => {
      const ready = paths.filter((path): path is string => Boolean(path));
      return ready.length ? disk.dragOut(ready) : undefined;
    })
    .catch((cause) =>
      notify({ message: messageOf(cause, "These couldn't be dragged out."), tone: "error" }),
    );
}

export function draggedItems(
  ids: ReadonlyArray<string>,
  shown: ReadonlyMap<string, FileItem>,
): FileItem[] {
  return ids.flatMap((id) => held.find((item) => item.id === id) ?? shown.get(id) ?? []);
}

export function takesDrop(place: FilesPlace): boolean {
  return landingOf(place) !== undefined;
}

const inside = (spot: Spot, into: Spot) => sameHome(spot, into) && folderOf(spot) === into.path;

/** Whether this is a cloud folder and the other one is it, or is somewhere in it. */
const holds = (spot: Spot, into: Spot) =>
  spot.source !== undefined &&
  sameHome(spot, into) &&
  (into.path === spot.path || into.path.startsWith(`${spot.path}/`));

/** Cloud storage and another computer exchange nothing directly, only through this computer. */
function reaches(item: FileItem, into: Spot): boolean {
  const from = item.source.kind;
  if (from === "computer") return into.source === undefined && spotOf(item) !== undefined;
  if (into.device !== null) return from === "disk";
  return into.source === undefined || from === "disk" || from === "source";
}

export function canDropIn(place: FilesPlace, items: FileItem[], copy: boolean): boolean {
  const into = landingOf(place);
  if (!into || !items.length || !items.every((item) => reaches(item, into))) return false;
  const spots = items.map(spotOf);
  if (spots.some((spot) => spot && holds(spot, into))) return false;
  return copy || !spots.every((spot) => spot && inside(spot, into));
}

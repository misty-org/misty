import { notify, tabSwitchScope } from "@misty/ui";
import { disk, readFileFromPath } from "@/features/files";
import { draggedFilesScope, holdDraggedFiles } from "@/shared/platform/dragged_files";
import { localPath, parentOf, type FileItem, type FilesPlace } from "./model";
import { messageOf } from "./format";
import { sourceOf } from "./sources";
import { openRemote } from "./sources/remote_source";

let held: FileItem[] = [];

export async function readItem(item: FileItem): Promise<File> {
  const path = localPath(item);
  if (path) return readFileFromPath(path);
  throw new Error(`${item.name} can't be read here.`);
}

export function carryFiles(items: FileItem[]): Record<string, string> {
  held = items;
  const carries: Record<string, string> = { [tabSwitchScope]: "" };
  const files = items.filter(
    (item) => !item.folder && !sourceOf(item).inTrash && localPath(item) !== undefined,
  );
  if (files.length)
    carries[draggedFilesScope] = holdDraggedFiles(
      files.map((item) => ({ name: item.name, read: () => readItem(item) })),
    );
  return carries;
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
  return place.kind === "disk" || place.kind === "project";
}

function inside(item: FileItem, place: FilesPlace): boolean {
  const path = localPath(item);
  return (
    (place.kind === "disk" || place.kind === "project") &&
    path !== undefined &&
    parentOf(path) === place.path
  );
}

export function canDropIn(place: FilesPlace, items: FileItem[], copy: boolean): boolean {
  if (!takesDrop(place) || !items.length) return false;
  return copy || !items.every((item) => inside(item, place));
}

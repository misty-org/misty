import { albumsApi, disk, peopleApi, sourcesApi } from "@/features/files";
import { diskItem, shownItem, sourceItem, type FileItem, type FilesPlace } from "./model";
import { createInSource, diskFolder, listTrash, projectFolder } from "./sources";

const shown = (items: FileItem[], hidden: boolean) =>
  hidden ? items : items.filter((item) => !item.hidden);

export async function listPlace(place: FilesPlace, hidden: boolean): Promise<FileItem[]> {
  switch (place.kind) {
    case "disk":
      return shown(await diskFolder.list(place.path, hidden), hidden);
    case "project":
      return shown(await projectFolder.list(place.path), hidden);
    case "recent":
      return (await disk.recent()).map(diskItem);
    case "starred":
      return (await disk.starred()).map(diskItem);
    case "screenshots":
    case "videos":
      return (await disk.collection(place.kind)).map(diskItem);
    case "tag":
      return [
        ...(await disk.tagged(place.name)).map(diskItem),
        ...(await sourcesApi.tagged(place.name).catch(() => [])).map(
          ({ source, writable, ...stat }) => sourceItem(source, stat, writable),
        ),
      ];
    case "trash":
      return listTrash();
    case "album":
      return (await albumsApi.items(place.id)).map(shownItem);
    case "person":
      return (await peopleApi.photos(place.id)).map(shownItem);
    case "map":
      return (await albumsApi.located()).map((found) => shownItem(found.item));
    case "source":
      if (place.photos)
        return (await sourcesApi.byDate(place.source)).map((stat) =>
          sourceItem(place.source, stat, place.writable),
        );
      return shown(
        (await sourcesApi.listDir(place.source, place.path)).map((stat) =>
          sourceItem(place.source, stat, place.writable),
        ),
        hidden,
      );
  }
}

export function createIn(
  place: FilesPlace,
  kind: "folder" | "file",
  name: string,
  granted: boolean,
): Promise<string> {
  if (place.kind === "disk" && granted) return diskFolder.create(place.path, kind, name);
  if (place.kind === "project")
    return granted
      ? diskFolder.create(place.path, kind, name)
      : projectFolder.create(place.path, kind, name);
  if (place.kind === "source" && place.writable)
    return createInSource(place.source, place.path, kind, name);
  return Promise.reject(new Error("Nothing can be made here."));
}

export const finderOrdered = (place: FilesPlace) =>
  place.kind === "disk" || place.kind === "project" || (place.kind === "source" && !place.photos);

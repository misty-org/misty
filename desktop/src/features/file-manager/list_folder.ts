import { albumsAPI, disk, sourcesAPI } from "@/features/files";
import { diskItem, shownItem, sourceItem, type FileItem, type FilesPlace } from "./model";
import { photosIn } from "./photos";
import { createInSource, createOnComputer, diskFolder, listComputer, listTrash } from "./sources";

const shown = (items: FileItem[], hidden: boolean) =>
  hidden ? items : items.filter((item) => !item.hidden);

export async function listPlace(place: FilesPlace, hidden: boolean): Promise<FileItem[]> {
  switch (place.kind) {
    case "disk":
      return shown(await diskFolder.list(place.path, hidden), hidden);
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
        ...(await sourcesAPI.tagged(place.name).catch(() => [])).map(
          ({ source, writable, ...stat }) => sourceItem(source, stat, writable),
        ),
      ];
    case "trash":
      return listTrash();
    case "album":
      return (await albumsAPI.items(place.id)).map(shownItem);
    case "map":
      return (await albumsAPI.located()).map((found) => shownItem(found.item));
    case "source":
      if (place.photos) return photosIn(place);
      return shown(
        (await sourcesAPI.listDir(place.source, place.path)).map((stat) =>
          sourceItem(place.source, stat, place.writable),
        ),
        hidden,
      );
    case "computer":
      return listComputer(place.device, place.path, hidden);
  }
}

export function createIn(
  place: FilesPlace,
  kind: "folder" | "file",
  name: string,
): Promise<string> {
  if (place.kind === "disk") return diskFolder.create(place.path, kind, name);
  if (place.kind === "source" && place.writable)
    return createInSource(place.source, place.path, kind, name);
  if (place.kind === "computer" && place.path && kind === "folder")
    return createOnComputer(place.device, place.path, name);
  return Promise.reject(new Error("Nothing can be made here."));
}

export const finderOrdered = (place: FilesPlace) =>
  place.kind === "disk" ||
  (place.kind === "source" && !place.photos) ||
  (place.kind === "computer" && place.path !== "");

import type {
  AlbumItemRef,
  FileEntry,
  FinderTag,
  ShownItem,
  SourceStat,
  TrashedItem,
} from "@/features/files";

export type FilesPlace =
  | { kind: "disk"; path: string }
  | { kind: "recent" }
  | { kind: "starred" }
  | { kind: "screenshots" }
  | { kind: "videos" }
  | { kind: "album"; id: string; name: string }
  | { kind: "map" }
  | { kind: "tag"; name: string; color: number }
  | { kind: "trash" }
  | {
      kind: "source";
      source: string;
      name: string;
      path: string;
      writable: boolean;
      photos?: boolean;
    }
  /** Another of the person's computers. With no path, the folders it offers to start from. */
  | { kind: "computer"; device: string; name: string; path: string };

export type FileSource =
  | { kind: "disk"; entry: FileEntry }
  | { kind: "trash"; item: TrashedItem }
  | { kind: "source"; source: string; stat: SourceStat; writable: boolean }
  /** `start` is a folder the computer offers to start from, which stays where it is. */
  | { kind: "computer"; device: string; entry: FileEntry; start?: boolean };

export interface FileItem {
  id: string;
  name: string;
  folder: boolean;
  size: number;
  modifiedMs: number;
  hidden: boolean;
  tags: FinderTag[];
  source: FileSource;
  found?: { snippet: string };
}

/** Only Windows parts folders with a backslash. Anywhere else it can be in a name. */
const onWindows = (path: string) => /^(?:[A-Za-z]:(?:[\\/]|$)|\\\\)/.test(path);
const separatorOf = (path: string) => (onWindows(path) ? "\\" : "/");
const partsOf = (path: string) => (onWindows(path) ? /[\\/]/ : /\//);
const withoutEnd = (path: string) => path.replace(onWindows(path) ? /[\\/]+$/ : /\/+$/, "");

export function nameOf(path: string): string {
  const trimmed = withoutEnd(path);
  return trimmed.split(partsOf(path)).pop() || trimmed || path;
}

export function parentOf(path: string): string {
  const separator = separatorOf(path);
  const trimmed = path.length > 1 ? withoutEnd(path) : path;
  const index = onWindows(path)
    ? Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"))
    : trimmed.lastIndexOf("/");
  if (index < 0) return trimmed;
  if (index === 0) return separator;
  const parent = trimmed.slice(0, index);
  return /^[A-Za-z]:$/.test(parent) ? `${parent}\\` : parent;
}

export function childOf(folder: string, name: string): string {
  const separator = separatorOf(folder);
  return folder.endsWith(separator) ? `${folder}${name}` : `${folder}${separator}${name}`;
}

export function checkName(name: string): string {
  if (!name.trim()) throw new Error("Give it a name.");
  if (name === "." || name === "..") throw new Error(`“${name}” can't be used as a name.`);
  if (/[\\/\0]/.test(name)) throw new Error("A name can't have a slash in it.");
  return name;
}

export function foldersBetween(root: string, path: string): string[] {
  if (path === root) return [root];
  const separator = separatorOf(root);
  const base = root.endsWith(separator) ? root : `${root}${separator}`;
  if (!path.startsWith(base)) return [path];
  const folders = [root];
  let at = root;
  for (const name of path.slice(base.length).split(partsOf(root)).filter(Boolean)) {
    at = childOf(at, name);
    folders.push(at);
  }
  return folders;
}

export function foldersAbove(path: string): string[] {
  const chain = [path];
  let at = path;
  for (let step = 0; step < 64; step += 1) {
    const up = parentOf(at);
    if (up === at) break;
    chain.unshift(up);
    at = up;
  }
  return chain;
}

export function placeFolder(place: FilesPlace): string | undefined {
  return place.kind === "disk" ? place.path : undefined;
}

export const computerKey = (device: string, path: string) => `computer:${device}:${path}`;

export function placeKey(place: FilesPlace): string {
  switch (place.kind) {
    case "disk":
      return `disk:${place.path}`;
    case "tag":
      return `tag:${place.name}`;
    case "album":
      return `album:${place.id}`;
    case "source":
      return `source:${place.source}:${place.photos ? "photos" : place.path}`;
    case "computer":
      return computerKey(place.device, place.path);
    default:
      return place.kind;
  }
}

export const samePlace = (a: FilesPlace, b: FilesPlace) => placeKey(a) === placeKey(b);

export const browsable = (place: FilesPlace) =>
  place.kind === "disk" || place.kind === "source" || place.kind === "computer";

export function placeInside(item: FileItem, from: FilesPlace): FilesPlace | undefined {
  if (!item.folder) return undefined;
  const source = item.source;
  if (source.kind === "disk") return { kind: "disk", path: source.entry.path };
  if (source.kind === "source" && from.kind === "source")
    return {
      kind: "source",
      source: source.source,
      name: from.name,
      path: source.stat.path,
      writable: from.writable,
    };
  if (source.kind === "computer" && from.kind === "computer")
    return {
      kind: "computer",
      device: source.device,
      name: from.name,
      path: source.entry.path,
    };
  return undefined;
}

export function localPath(item: FileItem): string | undefined {
  return item.source.kind === "disk" ? item.source.entry.path : undefined;
}

/** A folder or a file that can be copied and moved whole. */
export interface Spot {
  /** The computer it is on. Null is this one, or none for a storage place. */
  device: string | null;
  /** The storage place it is in. */
  source?: string;
  path: string;
}

export function spotOf(item: FileItem): Spot | undefined {
  const source = item.source;
  if (source.kind === "disk") return { device: null, path: source.entry.path };
  if (source.kind === "computer" && !source.start)
    return { device: source.device, path: source.entry.path };
  if (source.kind === "source" && source.writable)
    return { device: null, source: source.source, path: source.stat.path };
  return undefined;
}

/** The folder something is in. The top of a storage place is an empty path. */
export const folderOf = ({ source, path }: Spot) =>
  source === undefined ? parentOf(path) : path.slice(0, Math.max(0, path.lastIndexOf("/")));

const wherePart = ({ device, source }: Omit<Spot, "path">) => `${device ?? ""}|${source ?? ""}`;

/** Whether both are on the same computer or in the same storage place. */
export const sameHome = (a: Omit<Spot, "path">, b: Omit<Spot, "path">) =>
  wherePart(a) === wherePart(b);

/** The folder copies and moves can land in, when the place is one. */
export function landingOf(place: FilesPlace): Spot | undefined {
  if (place.kind === "disk") return { device: null, path: place.path };
  if (place.kind === "computer" && place.path) return { device: place.device, path: place.path };
  if (place.kind === "source" && place.writable && !place.photos)
    return { device: null, source: place.source, path: place.path };
  return undefined;
}

/** The item's id once it is at this spot. */
export const idAt = ({ device, source, path }: Spot) =>
  source !== undefined ? `${source}:${path}` : device === null ? path : computerKey(device, path);

/** Whether things can be dropped into this folder. */
export const takesItems = (item: FileItem) =>
  item.folder &&
  (item.source.kind === "disk" ||
    item.source.kind === "computer" ||
    (item.source.kind === "source" && item.source.writable));

const nameOrder = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

export function finderOrder(a: FileItem, b: FileItem): number {
  if (a.folder !== b.folder) return a.folder ? -1 : 1;
  return nameOrder.compare(a.name, b.name);
}

export function diskItem(entry: FileEntry): FileItem {
  return {
    id: entry.path,
    name: entry.name,
    folder: entry.kind === "folder",
    size: entry.size,
    modifiedMs: entry.modifiedMs,
    hidden: entry.hidden,
    tags: entry.tags ?? [],
    source: { kind: "disk", entry },
  };
}

export function computerItem(device: string, entry: FileEntry, start = false): FileItem {
  return {
    ...diskItem(entry),
    id: computerKey(device, entry.path),
    // Tags are this computer's to show and change, so another one's aren't shown.
    tags: [],
    source: { kind: "computer", device, entry, ...(start ? { start } : {}) },
  };
}

export function sourceItem(source: string, stat: SourceStat, writable: boolean): FileItem {
  return {
    id: `${source}:${stat.path}`,
    name: stat.name,
    folder: stat.folder,
    size: stat.size,
    modifiedMs: stat.modified,
    hidden: stat.name.startsWith("."),
    tags: stat.tags ?? [],
    source: { kind: "source", source, stat, writable },
  };
}

export function trashedItem(item: TrashedItem): FileItem {
  return {
    id: `trash:${item.id}`,
    name: item.name,
    folder: false,
    size: item.size,
    modifiedMs: item.trashedAt,
    hidden: false,
    tags: [],
    source: { kind: "trash", item },
  };
}

export function itemShape(item: FileItem): "folder" | "file" {
  if (item.folder) return "folder";
  const source = item.source;
  if (source.kind === "trash") return source.item.kind === "folder" ? "folder" : "file";
  return "file";
}

/** Its bytes are only online: drawing it would download it, or there is no file to read at all. */
export function isOnlineOnly({ source }: FileItem): boolean {
  if (source.kind === "disk" || source.kind === "computer") return source.entry.onlineOnly === true;
  return source.kind === "source" && source.stat.onlineOnly === true;
}

export function shownItem(item: ShownItem): FileItem {
  return item.kind === "disk"
    ? diskItem(item.entry)
    : sourceItem(item.source, item.stat, item.writable);
}

export function albumRef(item: FileItem): AlbumItemRef | undefined {
  if (item.source.kind === "disk") return { kind: "disk", path: item.source.entry.path };
  if (item.source.kind === "source")
    return { kind: "place", source: item.source.source, path: item.source.stat.path };
  return undefined;
}

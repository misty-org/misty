import {
  computerFiles,
  type ComputerHello,
  type ComputerPlace,
  type FileEntry,
} from "@/features/files";
import {
  checkName,
  computerItem,
  computerKey,
  foldersBetween,
  type FileItem,
} from "@/features/file-manager/model";
import type { FileSourceAdapter } from "./source_types";

const hellos = new Map<string, ComputerHello>();

async function helloOf(device: string): Promise<ComputerHello> {
  const hello = await computerFiles.hello(device);
  hellos.set(device, hello);
  return hello;
}

const startEntry = ({ name, path }: ComputerPlace): FileEntry => ({
  name,
  path,
  kind: "folder",
  size: 0,
  modifiedMs: 0,
  createdMs: 0,
  hidden: false,
});

const parts = new WeakSet<FileItem[]>();

/** Whether the computer sent only some of a very large folder. */
export const isPart = (items: FileItem[] | null) => items !== null && parts.has(items);

export async function listComputer(
  device: string,
  path: string,
  hidden: boolean,
): Promise<FileItem[]> {
  if (!path) {
    const { places } = await helloOf(device);
    return places.map((place) => computerItem(device, startEntry(place), true));
  }
  const { entries, truncated } = await computerFiles.list(device, path, hidden);
  const items = entries.map((entry) => computerItem(device, entry));
  if (truncated) parts.add(items);
  return items;
}

export async function createOnComputer(device: string, dir: string, name: string) {
  const made = await computerFiles.createFolder(device, dir, checkName(name));
  return computerKey(device, made.path);
}

const isUnder = (path: string, folder: string) =>
  path === folder ||
  (path.startsWith(folder) && (/[\\/]$/.test(folder) || /^[\\/]/.test(path.slice(folder.length))));

/** The folders from `root` down to `path`. From the start, through the nearest place offered there. */
export function foldersThere(device: string, root: string, path: string): string[] {
  if (root) return foldersBetween(root, path);
  if (!path) return [""];
  const nearest = (hellos.get(device)?.places ?? [])
    .map((place) => place.path)
    .filter((place) => isUnder(path, place))
    .sort((a, b) => b.length - a.length)[0];
  return ["", ...foldersBetween(nearest ?? path, path)];
}

/** What a person typed as a path on that computer, or null when it isn't a whole path. */
export async function pathThere(device: string, text: string): Promise<string | null> {
  if (text === "~" || text.startsWith("~/")) {
    const { home } = hellos.get(device) ?? (await helloOf(device));
    return `${home}${text.slice(1)}`;
  }
  return text.startsWith("/") || /^[A-Za-z]:[\\/]/.test(text) ? text : null;
}

const spot = (item: FileItem) => {
  if (item.source.kind !== "computer") throw new Error("That isn't on another computer.");
  return { device: item.source.device, path: item.source.entry.path };
};

const reading = {
  kind: "computer",
  local: false,
  inTrash: false,
  // It has to be fetched first: see use_fetched_file.
  previewUrl: () => undefined,
  readHead: async (item: FileItem, limit: number) => {
    const { device, path } = spot(item);
    return computerFiles.readHead(device, path, limit);
  },
} as const;

/** A folder the computer offers to start from. It can be opened, and nothing else. */
export const computerStart: FileSourceAdapter = { ...reading, canRename: false, canTrash: false };

export const computerSource: FileSourceAdapter = {
  ...reading,
  canRename: true,
  canTrash: true,
  rename: async (item, name) => {
    const { device, path } = spot(item);
    const renamed = await computerFiles.rename(device, path, checkName(name));
    return computerKey(device, renamed.path);
  },
  trash: async (items) => {
    const byDevice = new Map<string, string[]>();
    for (const { device, path } of items.map(spot))
      byDevice.set(device, [...(byDevice.get(device) ?? []), path]);
    const failed = [];
    for (const [device, paths] of byDevice)
      failed.push(...(await computerFiles.trash(device, paths)).failed);
    return { failed, cancelled: false };
  },
};

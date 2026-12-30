import { sourceFileUrl, sourcesAPI } from "@/features/file-access";
import type { FileItem } from "@/features/file-manager/model";
import type { Failure, PickedItem } from "@/features/file-access";
import { failuresOf, headOf, type FileSourceAdapter } from "./source_types";

const remoteOf = (item: FileItem) =>
  item.source.kind === "source"
    ? {
        id: item.source.source,
        path: item.source.stat.path,
        picked: { path: item.source.stat.path, folder: item.source.stat.folder },
      }
    : null;

const reading = {
  kind: "source",
  local: false,
  inTrash: false,
  previewUrl: (item: FileItem) => {
    if (item.source.kind !== "source") return undefined;
    const { stat } = item.source;
    return sourceFileUrl(item.source.source, stat.path, stat.etag ?? String(stat.modified));
  },
  readHead: async (item: FileItem, limit: number) => {
    const remote = remoteOf(item);
    if (!remote) throw new Error("That isn't in a place Misty reaches.");
    const bytes = await sourcesAPI.read(remote.id, remote.path, 0, limit + 1);
    return headOf(bytes, item.size, limit);
  },
} as const;

export const remoteSource: FileSourceAdapter = { ...reading, canRename: false, canTrash: false };

function bySourceId(items: FileItem[]) {
  const groups = new Map<string, PickedItem[]>();
  for (const item of items) {
    const remote = remoteOf(item);
    if (remote) groups.set(remote.id, [...(groups.get(remote.id) ?? []), remote.picked]);
  }
  return groups;
}

export const cloudSource: FileSourceAdapter = {
  ...reading,
  canRename: true,
  canTrash: true,
  rename: async (item, name) => {
    const remote = remoteOf(item);
    if (!remote) throw new Error("This item can't be renamed here.");
    const renamed = await sourcesAPI.rename(remote.id, remote.picked, name);
    return `${remote.id}:${renamed}`;
  },
  trash: async (items) => {
    const failed: Failure[] = [];
    for (const [id, picked] of bySourceId(items)) {
      const answer = await sourcesAPI.trash(id, picked);
      failed.push(...failuresOf(answer.failed));
      if (answer.cancelled) return { failed, cancelled: true };
    }
    return { failed, cancelled: false };
  },
};

export async function createInSource(
  source: string,
  folder: string,
  kind: "folder" | "file",
  name: string,
): Promise<string> {
  const made = await sourcesAPI.create(source, folder, name, kind);
  return `${source}:${made.path}`;
}

export async function openRemote(item: FileItem): Promise<string> {
  const remote = remoteOf(item);
  if (!remote) throw new Error("That isn't in a place Misty reaches.");
  return sourcesAPI.openCopy(remote.id, remote.path);
}

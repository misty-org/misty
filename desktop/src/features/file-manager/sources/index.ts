import type { FileItem } from "@/features/file-manager/model";
import { diskSource } from "./disk_source";
import { cloudSource, remoteSource } from "./remote_source";
import type { FileSourceAdapter, SourceKind } from "./source_types";
import { trashSource } from "./trash_source";

const adapters: Record<SourceKind, FileSourceAdapter> = {
  disk: diskSource,
  trash: trashSource,
  source: remoteSource,
};

export function sourceOf({ source }: FileItem): FileSourceAdapter {
  if (source.kind === "source" && source.writable) return cloudSource;
  return adapters[source.kind];
}

export function bySource(items: FileItem[]): [FileSourceAdapter, FileItem[]][] {
  const groups = new Map<FileSourceAdapter, FileItem[]>();
  for (const item of items) {
    const adapter = sourceOf(item);
    groups.set(adapter, [...(groups.get(adapter) ?? []), item]);
  }
  return [...groups];
}

export { diskFolder } from "./disk_source";
export { listTrash } from "./trash_source";
export { createInSource } from "./remote_source";
export { failuresOf, type FileSourceAdapter } from "./source_types";

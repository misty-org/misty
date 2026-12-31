import type { FileItem } from "@/features/file-manager/model";
import { diskSource } from "./diskSource";
import { cloudSource, remoteSource } from "./remoteSource";
import type { FileSourceAdapter, SourceKind } from "./sourceTypes";
import { trashSource } from "./trashSource";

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

export { diskFolder } from "./diskSource";
export { listTrash } from "./trashSource";
export { createInSource } from "./remoteSource";
export { failuresOf, type FileSourceAdapter } from "./sourceTypes";

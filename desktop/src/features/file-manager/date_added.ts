import type { FileItem } from "./model";

/** When an item came to its folder. Only a Mac keeps that, and not for every item. */
export function addedMsOf(item: FileItem): number | undefined {
  const { source } = item;
  if (source.kind !== "disk" && source.kind !== "computer") return undefined;
  const { addedMs } = source.entry;
  return addedMs && addedMs > 0 ? addedMs : undefined;
}

export const tagsText = (item: FileItem): string | undefined =>
  item.tags.map((tag) => tag.name).join(", ") || undefined;

/** One thing in an archive, as a computer or the phone lists it. Its path has a slash between names. */
export interface ArchiveItem {
  path: string;
  kind: "folder" | "file" | "link" | "package";
  size: number;
  modifiedMs?: number;
  /** It needs a password. */
  locked: boolean;
}

export interface ArchiveRow {
  path: string;
  name: string;
  folder: boolean;
  item?: ArchiveItem;
}

/**
 * What each folder of an archive holds, folders first and by name. Many archives list only files,
 * so the folders on the way to one are made here.
 */
export function archiveTree(items: readonly ArchiveItem[]): Map<string, ArchiveRow[]> {
  const rows = new Map<string, ArchiveRow>();
  const tree = new Map<string, ArchiveRow[]>([["", []]]);
  const add = (path: string, folder: boolean, item?: ArchiveItem) => {
    const known = rows.get(path);
    if (known) {
      known.item ??= item;
      if (folder && !known.folder) {
        known.folder = true;
        tree.set(path, []);
      }
      return;
    }
    const cut = path.lastIndexOf("/");
    const above = cut < 0 ? "" : path.slice(0, cut);
    if (above) add(above, true);
    const row = { path, name: path.slice(cut + 1), folder, item };
    rows.set(path, row);
    if (folder) tree.set(path, []);
    tree.get(above)?.push(row);
  };
  for (const item of items) add(item.path, item.kind === "folder", item);
  const order = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
  for (const held of tree.values())
    held.sort((a, b) => Number(b.folder) - Number(a.folder) || order.compare(a.name, b.name));
  return tree;
}

export const folderAbove = (path: string) =>
  path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";

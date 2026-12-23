import type { KeyboardEvent, MouseEvent, ReactNode } from "react";
import { ColumnBrowser, type ColumnBrowserColumn, type ColumnBrowserRow } from "@misty/ui";
import { carryFiles, draggedItems, dragOut } from "./file_drag";
import { columnRow } from "./FileItems";
import { wantsNewTab } from "./new_tab_press";
import { foldersBetween, placeInside, placeKey, type FileItem, type FilesPlace } from "./model";
import { foldersThere } from "./sources";
import { arrange } from "./store/arrange";
import type { FilesSort } from "./store/arrange_rules";
import { useListings, type ListingEntry } from "./store/listing_cache";

const arranged = new WeakMap<FileItem[], { sort: string; items: FileItem[] }>();

const rows = new WeakMap<FileItem, ColumnBrowserRow>();

function rowOf(item: FileItem, cut: boolean): ColumnBrowserRow {
  if (cut) return columnRow(item, true);
  let row = rows.get(item);
  if (!row) {
    row = columnRow(item, false);
    rows.set(item, row);
  }
  return row;
}

function columnItems(entry: ListingEntry, sort: FilesSort | undefined): FileItem[] | null {
  const items = entry.items;
  if (!items) return null;
  const sortKey = JSON.stringify(sort ?? null);
  const kept = arranged.get(items);
  if (kept?.sort === sortKey) return kept.items;
  const result = arrange(items, { needle: "", sort, finder: true });
  arranged.set(items, { sort: sortKey, items: result });
  return result;
}

function chain(root: FilesPlace, place: FilesPlace): FilesPlace[] {
  if (place.kind === "disk")
    return foldersBetween(root.kind === "disk" ? root.path : place.path, place.path).map(
      (path) => ({ kind: "disk", path }),
    );
  if (place.kind === "computer") {
    const from = root.kind === "computer" && root.device === place.device ? root.path : place.path;
    return foldersThere(place.device, from, place.path).map((path) => ({ ...place, path }));
  }
  return [place];
}

export function ColumnsView({
  root,
  place,
  hidden,
  sort,
  keep,
  selected,
  cut,
  preview,
  onPick,
  onFolder,
  onOpen,
  onOpenTab,
  menu,
  onDrop,
  onDwell,
}: {
  root: FilesPlace;
  place: FilesPlace;
  hidden: boolean;
  sort: FilesSort | undefined;
  /** What the filters leave of the open folder. The folders it is in still show whole. */
  keep?(item: FileItem): boolean;
  selected: readonly string[];
  cut: ReadonlySet<string>;
  preview?: ReactNode;
  onPick(folder: FilesPlace, id: string, event: MouseEvent | KeyboardEvent, order: string[]): void;
  /** The empty space of a folder's column was pressed. */
  onFolder(folder: FilesPlace): void;
  onOpen(item: FileItem): void;
  onOpenTab(folder: FilesPlace): void;
  menu(item: FileItem, folder: FilesPlace): ReactNode;
  onDrop(folder: FilesPlace, items: FileItem[], copy: boolean): void;
  onDwell(folder: FilesPlace, item: FileItem): void;
}) {
  const ancestors = chain(root, place);
  const listings = useListings(ancestors, hidden);
  const hereEntry = listings[listings.length - 1];
  const here = hereEntry ? (hereEntry.items ?? []) : [];
  const picked = selected.length === 1 ? here.find((item) => item.id === selected[0]) : undefined;
  const inside = picked ? placeInside(picked, place) : undefined;
  const places = inside ? [...ancestors, inside] : ancestors;
  const extra = useListings(inside ? [inside] : [], hidden);
  const all = inside ? [...listings, ...extra] : listings;
  const lists = all.map((entry, index) => {
    const items = columnItems(entry, sort);
    return keep && items && index === ancestors.length - 1 ? items.filter(keep) : items;
  });

  const byId = new Map<string, { item: FileItem; folder: FilesPlace }>();
  lists.forEach((items, index) => {
    for (const item of items ?? []) byId.set(item.id, { item, folder: places[index] });
  });

  const columns: ColumnBrowserColumn[] = places.map((folder, index) => {
    const entry = all[index];
    const next = places[index + 1];
    const items = lists[index] ?? null;
    const open =
      next && items
        ? items.find((item) => placeKey(placeInside(item, folder) ?? folder) === placeKey(next))
        : undefined;
    return {
      id: placeKey(folder),
      rows: items ? items.map((item) => rowOf(item, cut.has(item.id))) : null,
      error: entry?.status === "failed" ? entry.error : undefined,
      selected: index === ancestors.length - 1 ? selected : open ? [open.id] : [],
    };
  });

  const itemsById = new Map([...byId].map(([id, row]) => [id, row.item]));

  const folderOf = (id: string): FilesPlace | undefined => {
    const column = places.find((folder) => placeKey(folder) === id);
    if (column) return column;
    const row = byId.get(id);
    return row ? placeInside(row.item, row.folder) : undefined;
  };

  /** Opens the folder under the pointer in a new tab; false for anything else. */
  const openAside = (event: MouseEvent) => {
    const row = (event.target as Element).closest<HTMLElement>("[data-collection-drop]");
    const folder = row ? folderOf(row.dataset.collectionDrop ?? "") : undefined;
    if (folder) onOpenTab(folder);
    return folder !== undefined;
  };

  return (
    <div
      className="flex min-h-0 min-w-0 flex-1"
      onAuxClick={(event) => {
        if (event.button === 1) openAside(event);
      }}
      onDoubleClickCapture={(event) => {
        if (wantsNewTab(event) && openAside(event)) event.stopPropagation();
      }}
    >
      <ColumnBrowser
        label="Columns"
        className="min-h-0 flex-1"
        columns={columns}
        onSelect={(column, id, event) => {
          const order = (lists[column] ?? []).map((item) => item.id);
          onPick(places[column], id, event, order);
        }}
        onSpace={(column) => onFolder(places[column])}
        openKeys={false}
        onOpen={(_column, id) => {
          const row = byId.get(id);
          if (row) onOpen(row.item);
        }}
        menu={(column, id) => {
          const row = byId.get(id);
          return row ? menu(row.item, places[column]) : null;
        }}
        preview={preview}
        drag={{
          canDrop: (target) => folderOf(target) !== undefined,
          onDrop: (target, ids, copy) => {
            const folder = target === null ? places[places.length - 1] : folderOf(target);
            const items = draggedItems(ids, itemsById);
            if (folder && items.length) onDrop(folder, items, copy);
          },
          where: placeKey(place),
          onDwell: (target) => {
            const row = byId.get(target);
            if (row?.item.folder) onDwell(row.folder, row.item);
          },
          carries: (ids) => carryFiles(ids.flatMap((id) => byId.get(id)?.item ?? [])),
          onLeave: (ids) => dragOut(ids, itemsById),
        }}
      />
    </div>
  );
}

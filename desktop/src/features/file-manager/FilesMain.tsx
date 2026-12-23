import { ClipboardPaste, Eye, FilePlus, Files, FolderInput, FolderPlus } from "lucide-react";
import {
  useCallback,
  useId,
  useMemo,
  useState,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  type RefObject,
} from "react";
import {
  collectionItemDomId,
  CollectionItems,
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  EmptyState,
  ErrorState,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  PaneLoading,
  useCollectionDropPlaces,
  type CollectionDrag,
  type CollectionItem,
  type CollectionZoom,
} from "@misty/ui";
import { closedBySystem, disk } from "@/features/files";
import type { FilesView } from "./FilesToolbar";
import { fileColumns } from "./FileItems";
import { isMac, keys } from "./key_labels";
import { placeKey, type FilesPlace } from "./model";
import { useItemsFocus } from "./use_items_focus";
import { useDiskAccess } from "./use_disk_grant";
import { useKeptScroll } from "./use_kept_scroll";

export interface MainListing {
  status: "loading" | "failed" | "ready";
  /** What failed, when it isn't the folder. */
  title?: string;
  message?: string;
  /** What helps, when it isn't trying again. */
  action?: { label: string; run(): void };
  /** The search runs, but not over this computer's files: why there may be more to find. */
  partly?: string;
  retry(): void;
}

function emptyCopy(place: FilesPlace, narrowed: boolean): { line: string } {
  if (narrowed) return { line: "No items match this filter." };
  switch (place.kind) {
    case "recent":
      return { line: "Files you open show up here." };
    case "starred":
      return { line: "Star a file or folder to find it here." };
    case "screenshots":
      return { line: "Screenshots and screen recordings show up here." };
    case "videos":
      return { line: "Videos on this computer show up here." };
    case "tag":
      return { line: `Nothing is tagged ${place.name}.` };
    case "album":
      return { line: "Add pictures and videos to this album from their menu." };
    case "map":
      return { line: "Pictures and videos that say where they were taken show up here." };
    case "trash":
      return {
        line: isMac ? "The Trash is empty." : "Nothing Misty moved to the Trash is here.",
      };
    default:
      return { line: "This folder is empty." };
  }
}

export interface BackgroundMenu {
  create?: (kind: "folder" | "file") => void;
  foldersOnly?: boolean;
  paste?: () => void;
  duplicates?: () => void;
  goToFolder?: () => void;
  hidden?: { shown: boolean; toggle(): void };
}

function BackgroundRows({ menu }: { menu: BackgroundMenu }) {
  const { create, foldersOnly, paste, duplicates, goToFolder, hidden } = menu;
  return (
    <>
      {goToFolder ? (
        <>
          <MenuItem
            icon={FolderInput}
            label="Go to folder"
            shortcut={keys.goToFolder}
            onSelect={goToFolder}
          />
          <MenuSeparator />
        </>
      ) : null}
      {create ? (
        <>
          <MenuItem
            icon={FolderPlus}
            label="New folder"
            shortcut={keys.newFolder}
            onSelect={() => create("folder")}
          />
          {foldersOnly ? null : (
            <MenuItem icon={FilePlus} label="New file" onSelect={() => create("file")} />
          )}
        </>
      ) : null}
      {paste ? (
        <MenuItem icon={ClipboardPaste} label="Paste" shortcut={keys.paste} onSelect={paste} />
      ) : null}
      {duplicates ? (
        <>
          <MenuSeparator />
          <MenuItem icon={Files} label="Find duplicates" onSelect={duplicates} />
        </>
      ) : null}
      {hidden ? (
        <>
          <MenuSeparator />
          <MenuCheckItem
            icon={Eye}
            label="Show hidden files"
            checked={hidden.shown}
            onCheckedChange={hidden.toggle}
          />
        </>
      ) : null}
    </>
  );
}

export function FilesMain({
  place,
  view,
  zoom,
  sort,
  onSort,
  listing,
  items,
  searching,
  narrowed,
  selected,
  reveal,
  onShownOrder,
  onSelect,
  onSelectMany,
  drag,
  dropHere,
  background,
  columns,
  scrollRef,
  scroll,
  onKeyDown,
  onOpenAside,
}: {
  place: FilesPlace;
  view: FilesView;
  zoom: CollectionZoom;
  sort: { key: string; descending: boolean } | null;
  onSort(sort: { key: string; descending: boolean } | null): void;
  listing: MainListing;
  items: CollectionItem[];
  searching: boolean;
  /** A search or a filter leaves items out. */
  narrowed: boolean;
  selected: string[];
  reveal?: string;
  onShownOrder(ids: string[], perRow: number): void;
  onSelect(event: MouseEvent, id: string, onOpen: () => void): void;
  /** A box drawn over the items makes this the selection. */
  onSelectMany(ids: string[]): void;
  drag?: CollectionDrag;
  dropHere?: {
    canDrop(ids: ReadonlyArray<string>, copy: boolean): boolean;
    onDrop(ids: ReadonlyArray<string>, copy: boolean): void;
  };
  background: BackgroundMenu;
  columns?: ReactNode;
  scrollRef: RefObject<HTMLDivElement | null>;
  scroll: Map<string, number>;
  onKeyDown(event: KeyboardEvent<HTMLElement>): void;
  /** The middle button on an item. */
  onOpenAside(id: string): void;
}) {
  const [regionNode, setRegionNode] = useState<HTMLDivElement | null>(null);
  const regionRef = useMemo(() => ({ current: regionNode }), [regionNode]);
  const regionCallback = useCallback(
    (node: HTMLDivElement | null) => {
      scrollRef.current = node;
      setRegionNode(node);
    },
    [scrollRef],
  );
  const idBase = useId();
  const trashClosed = useDiskAccess() === "system" && place.kind === "trash";
  const inColumns = Boolean(columns) && !searching;
  const drawn = listing.status === "ready" && !inColumns;
  useItemsFocus(regionNode, items, idBase, drawn ? reveal : undefined);
  const current = useMemo(
    () => (drawn && reveal && items.some((item) => item.id === reveal) ? reveal : undefined),
    [drawn, items, reveal],
  );
  useCollectionDropPlaces(regionRef, {
    canDrop: (_place, ids, copy) => Boolean(dropHere?.canDrop(ids, copy)),
    onDrop: (_place, ids, copy) => dropHere?.onDrop(ids, copy),
  });
  const kept = useKeptScroll({
    area: regionNode,
    kept: scroll,
    place: placeKey(place),
    drawn: listing.status === "ready",
    reveal,
  });
  const itemAt = (target: Element) => {
    let node = target.closest(`[id^="${CSS.escape(idBase)}-"]`);
    while (node) {
      const { id } = node;
      const found = items.find((item) => collectionItemDomId(idBase, item.id) === id);
      if (found) return found.id;
      node = node.parentElement?.closest(`[id^="${CSS.escape(idBase)}-"]`) ?? null;
    }
    return undefined;
  };
  let body: ReactNode;
  if (listing.status === "loading") body = <PaneLoading label="Reading the folder" />;
  else if (
    (listing.status === "failed" && listing.message?.includes(closedBySystem)) ||
    (listing.status === "ready" && trashClosed && !items.length && !narrowed)
  )
    body = (
      <ErrorState
        title={trashClosed ? "macOS keeps the Trash closed" : "macOS keeps this folder closed"}
        line={
          trashClosed
            ? "Put items back in Finder, or give Misty Full Disk Access to see them here."
            : "Give Misty Full Disk Access to open it."
        }
        action={{
          label: "Open Full Disk Access",
          variant: "secondary",
          onClick: () => void disk.openFullDiskSettings(),
        }}
      />
    );
  else if (listing.status === "failed")
    body = (
      <ErrorState
        title={listing.title ?? "This folder couldn't open"}
        line={listing.message ?? "This folder couldn't open."}
        action={{
          label: listing.action?.label ?? "Try again",
          variant: "secondary",
          onClick: listing.action?.run ?? listing.retry,
        }}
      />
    );
  else if (inColumns) body = columns;
  else if (!items.length)
    body = (
      <EmptyState {...(listing.partly ? { line: listing.partly } : emptyCopy(place, narrowed))} />
    );
  else
    body = (
      <CollectionItems
        view={view === "grid" ? "grid" : "list"}
        columns={fileColumns}
        chooseColumns
        columnSetId="files"
        remember="files"
        sortResetKey={searching ? "search" : "folder"}
        gridLayout="icons"
        listIcons="inline"
        ordered
        sort={sort}
        onSortChange={onSort}
        onShownOrder={onShownOrder}
        reveal={kept.reveal}
        zoom={zoom}
        items={items}
        selectedIds={selected}
        onSelect={(event, id, onOpen) => {
          regionNode?.focus({ preventScroll: true });
          onSelect(event, id, onOpen);
        }}
        onBoxSelect={(ids) => {
          regionNode?.focus({ preventScroll: true });
          onSelectMany(ids);
        }}
        drag={drag}
        idBase={idBase}
      />
    );

  const hasMenu = Boolean(background.create || background.paste || background.duplicates);
  const region = (
    <div
      ref={regionCallback}
      role="group"
      aria-label="Items"
      aria-activedescendant={current && collectionItemDomId(idBase, current)}
      data-collection-place={dropHere ? "here" : undefined}
      tabIndex={0}
      onKeyDown={onKeyDown}
      onScrollCapture={kept.onScrollCapture}
      onMouseDown={(event) => {
        // Windows would start its own scrolling on the middle button.
        if (event.button === 1) event.preventDefault();
      }}
      onAuxClick={(event) => {
        const id = event.button === 1 ? itemAt(event.target as Element) : undefined;
        if (id !== undefined) onOpenAside(id);
      }}
      className={
        inColumns
          ? "flex min-h-0 flex-1"
          : view === "grid"
            ? "min-h-0 flex-1 overflow-y-auto px-2 pt-1"
            : "min-h-0 flex-1 overflow-y-auto"
      }
    >
      {body}
    </div>
  );
  if (!hasMenu && !background.hidden) return region;
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>{region}</ContextMenuTrigger>
      <ContextMenuContent>
        <BackgroundRows menu={background} />
      </ContextMenuContent>
    </ContextMenu>
  );
}

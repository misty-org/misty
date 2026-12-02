// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { FilesMap } from "./FilesMap";
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Portal, Surface, type CollectionItem } from "@misty/ui";
import { disk } from "@/features/files";
import { mimeFromName } from "./file_mime";
import { acceptsFile } from "@/features/spaces/apps/space_app_files";
import { keyCommands } from "./browser_parts";
import { ColumnsArea } from "./FilesColumnsArea";
import type { FilesDialogs } from "./dialogs/UseFilesDialogs";
import { FilesDialogsHost } from "./dialogs/UseFilesDialogs";
import { canCreateIn, canPasteIn, createFileActions, fail } from "./file_actions";
import { canDropIn, carryFiles, draggedItems, dragOut, takesDrop } from "./file_drag";
import { collectionItem } from "./FileItems";
import {
  useFilesChoices,
  type FilesPick,
  type FilesPickFooter,
  type FilesSort,
} from "./files_choices";
import { handleFilesKey } from "./files_keys";
import { useFilesReveal } from "./files_reveal";
import { FilesMain, type BackgroundMenu, type MainListing } from "./FilesMain";
import {
  PaneFooter,
  PaneInspector,
  PanePickFooter,
  PaneQuickLook,
  PaneSidebar,
  PaneToolbar,
} from "./FilesPaneParts";
import { ItemMenuFor } from "./ItemMenu";
import { finderOrdered } from "./list_folder";
import {
  browsable,
  localPath,
  parentOf,
  placeInside,
  placeKey,
  type FileItem,
  type FilesPlace,
} from "./model";
import { PaneContext, usePane, type PaneAPI } from "./pane_context";
import { useArranged } from "./store/arrange";
import { BrowserStoreContext, createBrowserStore, useBrowser } from "./store/browser_store";
import { refreshUnwatched, useListing } from "./store/listing_cache";
import { refreshPlaces, useLoadPlaces } from "./use_files_places";
import { useIndexSearch, useIndexStatus } from "./use_listing";
import { filtering, narrowOf, passes } from "./search_filters";
import { useTranscribed } from "./use_transcribed";
import { refreshUndo, runOperation } from "./use_operations";

export interface PaneSlots {
  toolbar: HTMLElement | null;
  tools: HTMLElement | null;
  sidebar: HTMLElement | null;
  inspector: HTMLElement | null;
  footer: HTMLElement | null;
}

const NO_ITEMS: FileItem[] = [];

const MainArea = memo(function MainArea({
  listing,
  items,
  searching,
  columns,
  background,
  drag,
  dropHere,
}: {
  listing: MainListing;
  items: CollectionItem[];
  searching: boolean;
  columns?: ReactNode;
  background: BackgroundMenu;
  drag: Parameters<typeof FilesMain>[0]["drag"];
  dropHere: Parameters<typeof FilesMain>[0]["dropHere"];
}) {
  const pane = usePane();
  const { store } = pane;
  const choices = useFilesChoices();
  const place = useBrowser((state) => state.place);
  const selected = useBrowser((state) => state.selected);
  const lead = useBrowser((state) => state.lead);
  const ids = useMemo(() => [...selected], [selected]);
  const scrollRef = useRef<HTMLDivElement>(null);
  const columnsShown = Boolean(columns);
  const orderIds = () => {
    const reported = pane.order.current;
    return reported.ids.length === pane.shown.current.size
      ? reported.ids
      : [...pane.shown.current.keys()];
  };
  const onShownOrder = useCallback(
    (shownIds: string[], perRow: number) => {
      pane.order.current = { ids: shownIds, perRow };
    },
    [pane],
  );
  return (
    <FilesMain
      place={place}
      view={columnsShown ? "columns" : choices.view}
      zoom={choices.zoom}
      sort={choices.sort ?? null}
      onSort={(next) =>
        choices.setSort(
          next ? { key: next.key as FilesSort["key"], descending: next.descending } : undefined,
        )
      }
      listing={listing}
      items={items}
      searching={searching}
      selected={ids}
      reveal={lead}
      onShownOrder={onShownOrder}
      onSelect={(event, id, onOpen) => {
        if (event.detail >= 2) return onOpen();
        store.getState().pick(id, orderIds(), event);
      }}
      drag={drag}
      dropHere={dropHere}
      background={background}
      columns={columns}
      scrollRef={scrollRef}
      onKeyDown={(event) =>
        handleFilesKey(
          event,
          keyCommands(pane, {
            setInfo: choices.setInfo,
            setView: choices.setView,
            toggleHidden: choices.toggleHidden,
            focusSearch: () => pane.searchRef.current?.focus(),
          }),
          columnsShown,
        )
      }
    />
  );
});

const months = new Intl.DateTimeFormat(undefined, {
  month: "long",
  year: "numeric",
  timeZone: "UTC",
});

const monthOf = (ms: number) => (ms > 0 ? months.format(new Date(ms)) : "Undated");

function PaneBody({
  slots,
  footer,
  onTransfers,
}: {
  slots: PaneSlots;
  footer?: FilesPickFooter;
  onTransfers?: () => void;
}) {
  const pane = usePane();
  const { store, granted, pick, actions } = pane;
  const choices = useFilesChoices();
  const { hidden, sort, view } = choices;
  const place = useBrowser((state) => state.place);
  const query = useBrowser((state) => state.query);
  const filters = useBrowser((state) => state.filters);
  const listing = useListing(place, hidden);
  const index = useIndexStatus(granted);
  const searched = useIndexSearch(
    place,
    query,
    index,
    filters.where === "everywhere",
    filters.by === "meaning",
    narrowOf(filters),
  );
  const found = searched
    ? searched.status === "ready"
      ? searched.items
      : NO_ITEMS
    : (listing.items ?? NO_ITEMS);
  const transcribed = useTranscribed(
    found,
    place.kind === "videos" && filters.transcribed === true,
  );
  const [chosen, setChosen] = useState<ReadonlySet<string> | null>(null);
  const onMap = place.kind === "map";
  useEffect(() => setChosen(null), [onMap]);
  const base = useMemo(() => {
    const pinned = onMap && chosen ? found.filter((item) => chosen.has(item.id)) : found;
    const heard = transcribed
      ? pinned.filter((item) => {
          const path = localPath(item);
          return path !== undefined && transcribed.has(path);
        })
      : pinned;
    if (!filtering(filters)) return heard;
    const now = Date.now();
    return heard.filter((item) => passes(item, filters, now));
  }, [found, filters, transcribed, onMap, chosen]);
  const accept = pick?.accept;
  const foldersOnly = Boolean(pick?.folders);
  const accepted = useMemo(
    () =>
      foldersOnly
        ? base.filter((item) => item.folder)
        : accept?.length
          ? base.filter(
              (item) => item.folder || acceptsFile(accept, mimeFromName(item.name), item.name),
            )
          : base,
    [base, accept, foldersOnly],
  );
  const needle = searched ? "" : query.trim().toLocaleLowerCase();
  const items = useArranged(accepted, {
    needle,
    sort,
    finder: !searched && finderOrdered(place),
  });
  const shown = useMemo(() => new Map(items.map((item) => [item.id, item])), [items]);
  useLayoutEffect(() => {
    pane.shown.current = shown;
  }, [pane, shown]);

  const cards = useRef(new WeakMap<FileItem, CollectionItem>());
  const byMonth =
    place.kind === "source" && place.photos === true && (!sort || sort.key === "modified");
  const collection = useMemo(
    () =>
      items.map((item) => {
        const kept = cards.current.get(item);
        if (kept) return byMonth ? { ...kept, group: monthOf(item.modifiedMs) } : kept;
        const made = collectionItem(item, {
          onOpen: actions.open,
          menu: () => <ItemMenuFor item={item} />,
          onMenuOpen: () => {
            const state = store.getState();
            if (!state.selected.has(item.id)) state.select([item.id]);
          },
          dropTarget: item.folder && localPath(item) !== undefined,
        });
        cards.current.set(item, made);
        return byMonth ? { ...made, group: monthOf(item.modifiedMs) } : made;
      }),
    [items, actions, store, byMonth],
  );

  const drag = useMemo(
    () =>
      !browsable(place)
        ? undefined
        : {
            canDrop: (target: string) => {
              const item = shown.get(target);
              return Boolean(item?.folder && localPath(item) !== undefined);
            },
            onDrop: (target: string | null, ids: string[], copy: boolean) => {
              const dropped = draggedItems(ids, shown);
              const into = target ? shown.get(target) : undefined;
              const destination = into ? placeInside(into, place) : place;
              if (destination) actions.dropInto(destination, dropped, copy);
            },
            where: placeKey(place),
            onDwell: (target: string) => {
              const into = shown.get(target);
              const inside = into ? placeInside(into, place) : undefined;
              if (inside) store.getState().go(inside);
            },
            carries: (ids: ReadonlyArray<string>) =>
              carryFiles(ids.flatMap((id) => shown.get(id) ?? [])),
            onLeave: (ids: ReadonlyArray<string>) => dragOut(ids, shown),
          },
    [place, shown, actions, store],
  );
  const dropHere = useMemo(
    () =>
      !takesDrop(place)
        ? undefined
        : {
            canDrop: (ids: ReadonlyArray<string>, copy: boolean) =>
              canDropIn(place, draggedItems(ids, shown), copy),
            onDrop: (ids: ReadonlyArray<string>, copy: boolean) =>
              actions.dropInto(place, draggedItems(ids, shown), copy),
          },
    [place, shown, actions],
  );

  const hiddenToggle = browsable(place)
    ? { shown: hidden, toggle: choices.toggleHidden }
    : undefined;
  const hasItems = items.length > 0;
  const background = useMemo(
    (): BackgroundMenu => ({
      create: canCreateIn(place, granted) ? actions.create : undefined,
      paste: canPasteIn(place, granted) ? () => void actions.paste() : undefined,
      duplicates:
        granted && place.kind === "disk" ? () => actions.duplicates(place.path) : undefined,
      goToFolder: granted ? () => store.getState().editPath() : undefined,
      hidden: hiddenToggle,
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [place, granted, actions, store, hasItems, hidden, choices.toggleHidden],
  );

  const searching = Boolean(query.trim());
  const columnsShown = view === "columns" && browsable(place);
  const ready = listing.items !== null;
  const mainListing = useMemo((): MainListing => {
    if (searched)
      return {
        status: searched.status,
        message: searched.status === "failed" ? searched.message : undefined,
        retry: listing.retry,
      };
    return {
      status: ready ? "ready" : listing.status,
      message: listing.error,
      retry: listing.retry,
    };
  }, [searched, ready, listing.status, listing.error, listing.retry]);

  return (
    <div className="relative flex size-full min-h-0 min-w-0 flex-col">
      <Surface tone="page" className="flex min-h-0 flex-1 flex-col">
        {onMap ? (
          <div className="min-h-0 basis-1/2">
            <FilesMap onChosen={setChosen} />
          </div>
        ) : null}
        <MainArea
          listing={mainListing}
          items={collection}
          searching={searching}
          columns={
            columnsShown && !searching ? (
              <ColumnsArea shown={shown} hidden={hidden} sort={sort} />
            ) : undefined
          }
          background={background}
          drag={drag}
          dropHere={dropHere}
        />
        <PaneFooter shown={shown} count={mainListing.status === "ready" ? items.length : null} />
      </Surface>
      {slots.toolbar ? (
        <Portal container={slots.toolbar}>
          <PaneToolbar
            shown={shown}
            empty={items.length === 0}
            onTransfers={onTransfers}
            tools={slots.tools}
          />
        </Portal>
      ) : null}
      {slots.sidebar ? (
        <Portal container={slots.sidebar}>
          <PaneSidebar shown={shown} />
        </Portal>
      ) : null}
      {slots.inspector ? (
        <Portal container={slots.inspector}>
          <PaneInspector shown={shown} hidden={hidden} />
        </Portal>
      ) : null}
      {pick && footer && slots.footer ? (
        <Portal container={slots.footer}>
          <PanePickFooter shown={shown} footer={footer} />
        </Portal>
      ) : null}
      <PaneQuickLook />
    </div>
  );
}

export function FilesPane({
  granted,
  start,
  pick,
  footer,
  slots,
  onTransfers,
}: {
  granted: boolean;
  start: FilesPlace;
  pick?: FilesPick;
  footer?: FilesPickFooter;
  slots: PaneSlots;
  onTransfers?: () => void;
}) {
  const [store] = useState(() => createBrowserStore(start, pick ? pick.multiple : true));
  const dialogs = useRef<FilesDialogs | null>(null);
  const pickRef = useRef(pick);
  useLayoutEffect(() => {
    pickRef.current = pick;
  });
  const shown = useRef(new Map<string, FileItem>());
  const order = useRef({ ids: [] as string[], perRow: 1 });
  const searchRef = useRef<HTMLInputElement>(null);
  const [pane] = useState((): PaneAPI => {
    const changed = () => {
      refreshUnwatched();
      refreshUndo();
      refreshPlaces();
      store.getState().bump();
    };
    const actions = createFileActions({
      store,
      granted,
      run: (label, work, where) =>
        runOperation(label, work, where, {
          started: (opId) => store.getState().setOp(opId),
          ended: (opId) => {
            if (store.getState().opId === opId) store.getState().setOp(null);
          },
        }),
      ask: () => dialogs.current,
      changed,
      pick: pick
        ? (items) => pickRef.current?.onPick(items.filter((item) => !item.folder))
        : undefined,
    });
    return { store, granted, pick, actions, shown, order, searchRef };
  });
  const value = useMemo(() => ({ ...pane, pick }), [pane, pick]);
  useLoadPlaces(granted);

  const reveal = useFilesReveal();
  useEffect(() => {
    if (!reveal.path || !granted || pick) return;
    store
      .getState()
      .go({ kind: "disk", path: parentOf(reveal.path) }, { select: [reveal.path], root: true });
    useFilesReveal.setState({ path: null });
  }, [reveal.path, reveal.at, granted, pick, store]);

  const onDialogs = useCallback((next: FilesDialogs | null) => {
    dialogs.current = next;
  }, []);
  const trashFound = useCallback(
    async (paths: string[]) => {
      try {
        await disk.trash(paths);
      } catch (cause) {
        fail(cause, "Couldn't move it to the Trash.");
      } finally {
        refreshUnwatched();
        refreshUndo();
        store.getState().bump();
      }
    },
    [store],
  );

  return (
    <BrowserStoreContext.Provider value={store}>
      <PaneContext.Provider value={value}>
        <PaneBody slots={slots} footer={footer} onTransfers={onTransfers} />
        <FilesDialogsHost onReady={onDialogs} trash={trashFound} apply={pane.actions.applyPlan} />
      </PaneContext.Provider>
    </BrowserStoreContext.Provider>
  );
}

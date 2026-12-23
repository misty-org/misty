// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { FilesMap } from "./FilesMap";
import {
  memo,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Portal, Surface, type CollectionItem } from "@misty/ui";
import type { IndexStatus } from "@/features/files";
import { keyCommands } from "./browser_parts";
import { ColumnsArea } from "./FilesColumnsArea";
import { failedState } from "./computer_states";
import { canCreateIn, canPasteIn, createsFiles } from "./file_actions";
import { canDropIn, carryFiles, dragAcross, draggedItems, dragOut, takesDrop } from "./file_drag";
import { collectionItem } from "./FileItems";
import { useFilesChoices, type FilesSort } from "./files_choices";
import { handleFilesKey } from "./files_keys";
import { FilesMain, type BackgroundMenu, type MainListing } from "./FilesMain";
import { PaneFooter, PaneInspector, PaneQuickLook, PaneToolbar } from "./FilesPaneParts";
import { ItemMenuFor } from "./ItemMenu";
import { finderOrdered } from "./list_folder";
import { browsable, placeInside, placeKey, takesItems, type FileItem } from "./model";
import { wantsNewTab } from "./new_tab_press";
import { UnpinDialog } from "./PinRows";
import { isPart } from "./sources";
import { PaneContext, usePane, type PaneAPI } from "./pane_context";
import { useArranged } from "./store/arrange";
import { BrowserStoreContext, useBrowser } from "./store/browser_store";
import { useListing } from "./store/listing_cache";
import { useTabsStore } from "./store/tabs_store";
import { useIndexSearch, useIndexStatus } from "./use_listing";
import { filtering, narrowOf, passes } from "./search_filters";

/** Where the active pane draws its toolbar and inspector; the other pane is given none. */
export interface PaneSlots {
  toolbar: HTMLElement | null;
  tools: HTMLElement | null;
  inspector: HTMLElement | null;
}

export const NO_SLOTS: PaneSlots = { toolbar: null, tools: null, inspector: null };

const NO_ITEMS: FileItem[] = [];

const MainArea = memo(function MainArea({
  listing,
  items,
  searching,
  narrowed,
  columns,
  background,
  drag,
  dropHere,
  active,
}: {
  active: boolean;
  listing: MainListing;
  items: CollectionItem[];
  searching: boolean;
  narrowed: boolean;
  columns?: ReactNode;
  background: BackgroundMenu;
  drag: Parameters<typeof FilesMain>[0]["drag"];
  dropHere: Parameters<typeof FilesMain>[0]["dropHere"];
}) {
  const pane = usePane();
  const tabs = useTabsStore();
  const { store } = pane;
  const choices = useFilesChoices();
  const place = useBrowser((state) => state.place);
  const selected = useBrowser((state) => state.selected);
  const lead = useBrowser((state) => state.lead);
  const ids = useMemo(() => [...selected], [selected]);
  const columnsShown = Boolean(columns);
  const orderIds = () => {
    const reported = pane.order.current;
    return reported.ids.length === pane.shown.current.size
      ? reported.ids
      : [...pane.shown.current.keys()];
  };
  /** Opens a folder in a new tab; false for a file. */
  const openTab = (id: string) => {
    const item = pane.shown.current.get(id);
    const inside = item && placeInside(item, place);
    if (inside) tabs.getState().openTab(inside);
    return Boolean(inside);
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
      narrowed={narrowed}
      selected={ids}
      reveal={lead}
      onShownOrder={onShownOrder}
      onSelect={(event, id, onOpen) => {
        if (event.detail >= 2) return wantsNewTab(event) && openTab(id) ? undefined : onOpen();
        store.getState().pick(id, orderIds(), event);
      }}
      onSelectMany={(next) => store.getState().select(next)}
      drag={drag}
      dropHere={dropHere}
      background={background}
      columns={columns}
      scrollRef={pane.area}
      scroll={pane.scroll}
      onOpenAside={openTab}
      onKeyDown={(event) => {
        if (!active) return;
        const commands = keyCommands(pane, {
          setInfo: choices.setInfo,
          setView: choices.setView,
          toggleHidden: choices.toggleHidden,
          focusSearch: () => pane.searchRef.current?.focus(),
          tabs,
        });
        // Tab goes to the button that tries again before it goes to the next pane.
        if (listing.status === "failed") commands.nextPane = undefined;
        handleFilesKey(event, commands, columnsShown);
      }}
    />
  );
});

const notSearched: Partial<Record<IndexStatus["state"], string>> = {
  indexing: "This computer is still being indexed, so its files aren't searched yet.",
  off: "This computer isn't indexed, so its files aren't searched.",
};

const months = new Intl.DateTimeFormat(undefined, {
  month: "long",
  year: "numeric",
  timeZone: "UTC",
});

const monthOf = (ms: number) => (ms > 0 ? months.format(new Date(ms)) : "Undated");

function PaneBody({
  slots,
  active,
  onTransfers,
}: {
  slots: PaneSlots;
  active: boolean;
  onTransfers: () => void;
}) {
  const pane = usePane();
  const { store, actions } = pane;
  const choices = useFilesChoices();
  const { hidden, sort, view } = choices;
  const place = useBrowser((state) => state.place);
  const query = useBrowser((state) => state.query);
  const filters = useBrowser((state) => state.filters);
  const listing = useListing(place, hidden);
  const index = useIndexStatus();
  const everywhere = filters.where === "everywhere";
  const revision = useBrowser((state) => state.revision);
  const searched = useIndexSearch(place, query, index, everywhere, narrowOf(filters), revision);
  const found = searched
    ? searched.status === "ready"
      ? searched.items
      : NO_ITEMS
    : (listing.items ?? NO_ITEMS);
  const [chosen, setChosen] = useState<ReadonlySet<string> | null>(null);
  const onMap = place.kind === "map";
  useEffect(() => setChosen(null), [onMap]);
  const base = useMemo(() => {
    const pinned = onMap && chosen ? found.filter((item) => chosen.has(item.id)) : found;
    if (!filtering(filters)) return pinned;
    const now = Date.now();
    return pinned.filter((item) => passes(item, filters, now));
  }, [found, filters, onMap, chosen]);
  const needle = searched ? "" : query.trim().toLocaleLowerCase();
  const { items, ready: inOrder } = useArranged(
    base,
    { needle, sort, finder: !searched && finderOrdered(place) },
    `${placeKey(place)}|${searched ? "search" : ""}`,
  );
  const shown = useMemo(() => new Map(items.map((item) => [item.id, item])), [items]);
  useLayoutEffect(() => {
    pane.shown.current = shown;
  }, [pane, shown]);
  useEffect(() => () => store.getState().setQuick(null), [store]);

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
          dropTarget: takesItems(item),
        });
        cards.current.set(item, made);
        return byMonth ? { ...made, group: monthOf(item.modifiedMs) } : made;
      }),
    [items, actions, store, byMonth],
  );

  const results = useId();
  const drag = useMemo(
    () =>
      !browsable(place)
        ? undefined
        : {
            canDrop: (target: string) => {
              const item = shown.get(target);
              return item !== undefined && takesItems(item);
            },
            onDrop: (target: string | null, ids: string[], copy: boolean) => {
              const dropped = draggedItems(ids, shown);
              const into = target ? shown.get(target) : undefined;
              const destination = into ? placeInside(into, place) : place;
              if (destination) actions.dropInto(destination, dropped, copy, dragAcross());
            },
            // What a search found may lie deeper, so it isn't dragged from the folder itself.
            where: searched ? `${placeKey(place)}|${results}` : placeKey(place),
            canDropHere: (ids: ReadonlyArray<string>, copy: boolean) =>
              !takesDrop(place) || canDropIn(place, draggedItems(ids, shown), copy),
            onDwell: (target: string) => {
              const into = shown.get(target);
              const inside = into ? placeInside(into, place) : undefined;
              if (inside) store.getState().go(inside);
            },
            carries: (ids: ReadonlyArray<string>) =>
              carryFiles(ids.flatMap((id) => shown.get(id) ?? [])),
            onLeave: (ids: ReadonlyArray<string>) => dragOut(ids, shown),
          },
    [place, shown, actions, store, searched, results],
  );
  const dropHere = useMemo(
    () =>
      !takesDrop(place)
        ? undefined
        : {
            canDrop: (ids: ReadonlyArray<string>, copy: boolean) =>
              canDropIn(place, draggedItems(ids, shown), copy),
            onDrop: (ids: ReadonlyArray<string>, copy: boolean) =>
              actions.dropInto(place, draggedItems(ids, shown), copy, dragAcross()),
          },
    [place, shown, actions],
  );

  const hiddenToggle = browsable(place)
    ? { shown: hidden, toggle: choices.toggleHidden }
    : undefined;
  const hasItems = items.length > 0;
  const background = useMemo(
    (): BackgroundMenu => ({
      create: canCreateIn(place) ? actions.create : undefined,
      foldersOnly: !createsFiles(place),
      paste: canPasteIn(place) ? () => void actions.paste() : undefined,
      duplicates: place.kind === "disk" ? () => actions.duplicates(place.path) : undefined,
      goToFolder: () => store.getState().editPath(),
      hidden: hiddenToggle,
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [place, actions, store, hasItems, hidden, choices.toggleHidden],
  );

  const searching = Boolean(query.trim());
  const columnsShown = view === "columns" && browsable(place);
  const ready = listing.items !== null;
  const mainListing = useMemo((): MainListing => {
    if (searched)
      return {
        status: searched.status === "ready" && !inOrder ? "loading" : searched.status,
        title: "Search couldn't run",
        message: searched.status === "failed" ? searched.message : undefined,
        partly: everywhere
          ? notSearched[index.state]
          : searched.status === "ready"
            ? searched.partly
            : undefined,
        retry: searched.status === "failed" ? searched.retry : listing.retry,
      };
    return {
      status: ready ? (inOrder ? "ready" : "loading") : listing.status,
      ...failedState(listing.code),
      message: listing.error,
      partly: isPart(listing.items) ? "This folder is too big to show whole." : undefined,
      retry: listing.retry,
    };
  }, [
    searched,
    ready,
    inOrder,
    everywhere,
    index.state,
    listing.status,
    listing.items,
    listing.code,
    listing.error,
    listing.retry,
  ]);

  return (
    <div className="relative flex size-full min-h-0 min-w-0 flex-col">
      <Surface tone="page" className="flex min-h-0 flex-1 flex-col">
        {onMap ? (
          <div className="min-h-0 basis-1/2">
            <FilesMap onChosen={setChosen} />
          </div>
        ) : null}
        <MainArea
          active={active}
          listing={mainListing}
          items={collection}
          searching={searching}
          narrowed={searching || filtering(filters)}
          columns={
            columnsShown && !searching ? (
              <ColumnsArea shown={shown} hidden={hidden} sort={sort} />
            ) : undefined
          }
          background={background}
          drag={drag}
          dropHere={dropHere}
        />
        <PaneFooter
          shown={shown}
          count={mainListing.status === "ready" ? items.length : null}
          note={items.length ? mainListing.partly : undefined}
        />
      </Surface>
      {slots.toolbar ? (
        <Portal container={slots.toolbar}>
          <PaneToolbar shown={shown} onTransfers={onTransfers} tools={slots.tools} />
        </Portal>
      ) : null}
      {slots.inspector ? (
        <Portal container={slots.inspector}>
          <PaneInspector shown={shown} hidden={hidden} />
        </Portal>
      ) : null}
      <PaneQuickLook />
      {active ? <UnpinDialog /> : null}
    </div>
  );
}

/** One tab's files. Only a tab that shows is drawn, reads its folder and hears keys. */
export function FilesPane({
  pane,
  ...props
}: {
  pane: PaneAPI;
  slots: PaneSlots;
  active: boolean;
  onTransfers: () => void;
}) {
  return (
    <BrowserStoreContext.Provider value={pane.store}>
      <PaneContext.Provider value={pane}>
        <PaneBody {...props} />
      </PaneContext.Provider>
    </BrowserStoreContext.Provider>
  );
}
